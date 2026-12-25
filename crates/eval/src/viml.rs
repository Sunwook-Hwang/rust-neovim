//! VimL parser input and inline vectors keep Native allocation and ABI ownership.
pub mod expressions;
pub mod retired;
use crate::value::mbyte::{self, Conversion};
use core::{
    ffi::{CStr, c_void},
    mem::{MaybeUninit, size_of},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Line {
    pub data: *const u8,
    pub size: usize,
    pub allocated: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}
pub use reovim_base::viml_vec::{Vector, destroy, initialize, push};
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
    pub start: Position,
    pub end: usize,
    pub group: *const u8,
}
#[repr(C)]
pub struct State {
    reader: Reader,
    pub position: Position,
    stack: Vector<StateItem, 16>,
    colors: *mut Vector<Highlight, 16>,
    pub(crate) can_continue: bool,
}
/// # Safety
/// Cookie points to the caller's live cursor into an array of ParserLine records.
pub unsafe extern "C" fn reovim_viml_simple_line(cookie: *mut c_void, line: *mut Line) {
    // SAFETY: Caller guarantees `cookie` points to a live `*const Line` cursor and `line` is writable.
    unsafe {
        let cursor = cookie.cast::<*const Line>();
        *line = **cursor;
        *cursor = (*cursor).add(1);
    }
}
fn reovim_viml_reader_line(reader: &mut Reader) -> Line {
    // SAFETY: `Reader` is only constructed inside `State` via `reovim_viml_init`,
    // which guarantees `get_line`, `cookie`, `conversion`, and `lines` are initialized.
    unsafe {
        let mut line = MaybeUninit::<Line>::uninit();
        (reader.get_line.expect("parser line getter"))(reader.cookie, line.as_mut_ptr());
        let mut line = line.assume_init();
        if reader.conversion.kind != 0 && line.size != 0 {
            let mut converted = Line {
                data: ptr::null(),
                size: line.size,
                allocated: true,
            };
            converted.data = mbyte::reovim_string_convert_ext(
                ptr::addr_of!(reader.conversion),
                line.data.cast_mut(),
                &mut converted.size,
                ptr::null_mut(),
            );
            if line.allocated {
                crate::allocation::xfree(line.data.cast_mut().cast());
            }
            line = converted;
        }
        push(ptr::addr_of_mut!(reader.lines), line);
        line
    }
}

impl State {
    pub(crate) fn line_bytes(&self, index: usize) -> Option<&[u8]> {
        if index >= self.reader.lines.size {
            return None;
        }
        // SAFETY: `State` is only constructed via `reovim_viml_init`; buffered lines are valid.
        unsafe {
            let line = *self.reader.lines.items.add(index);
            if line.data.is_null() {
                None
            } else {
                Some(core::slice::from_raw_parts(line.data, line.size))
            }
        }
    }

    pub(crate) fn last_line_len(&self) -> usize {
        self.reader
            .lines
            .size
            .checked_sub(1)
            .and_then(|i| self.line_bytes(i))
            .map_or(0, <[u8]>::len)
    }

    pub(crate) fn has_colors(&self) -> bool {
        !self.colors.is_null()
    }

    pub(crate) fn colors_mut(&mut self) -> Option<&mut [Highlight]> {
        if self.colors.is_null() {
            return None;
        }
        // SAFETY: `State` is only constructed via `reovim_viml_init`; non-null `colors` is initialized.
        unsafe {
            let colors = &mut *self.colors;
            Some(if colors.size == 0 {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(colors.items, colors.size)
            })
        }
    }
}

pub(crate) fn reovim_viml_remaining_line(state: &mut State) -> Option<(&[u8], usize)> {
    if state.position.line == state.reader.lines.size {
        let _ = reovim_viml_reader_line(&mut state.reader);
    }
    let last_idx = state.reader.lines.size.checked_sub(1)?;
    crate::viml::retired::reovim_viml_check(state.position.line == last_idx);
    let line = state.line_bytes(last_idx)?;
    let full_size = line.len();
    let bytes = line.get(state.position.column..).unwrap_or(&[]);
    Some((bytes, full_size))
}
/// # Safety
/// Owns buffered allocated lines and the vector allocations established during parsing.
pub unsafe extern "C" fn reovim_viml_destroy(state: *mut State) {
    // SAFETY: Caller guarantees `state` is initialized and owns its buffered lines and vectors.
    unsafe {
        let mut i = 0;
        while i < (*state).reader.lines.size {
            let line = *(*state).reader.lines.items.add(i);
            if line.allocated {
                crate::allocation::xfree(line.data.cast_mut().cast());
            }
            i += 1;
        }
        destroy(ptr::addr_of_mut!((*state).reader.lines));
        (*state).reader.lines.size = 0;
        (*state).reader.lines.items = ptr::null_mut();
        (*state).colors = ptr::null_mut();
        destroy(ptr::addr_of_mut!((*state).stack));
    }
}
/// # Safety
/// Initializes in place because inline vector pointers refer into the output state itself.
pub unsafe extern "C" fn reovim_viml_init(
    state: *mut State,
    get_line: unsafe extern "C" fn(*mut c_void, *mut Line),
    cookie: *mut c_void,
    colors: *mut Vector<Highlight, 16>,
) {
    // SAFETY: Caller guarantees `state` points to writable `State` storage and `get_line`/`colors` are valid.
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
pub(crate) fn reovim_viml_advance(state: &mut State, line_size: usize, length: usize) {
    crate::viml::retired::reovim_viml_check(
        state.position.line == state.reader.lines.size.wrapping_sub(1),
    );
    let column = state.position.column.wrapping_add(length);
    if column >= line_size {
        state.position.line = state.position.line.wrapping_add(1);
        state.position.column = 0;
    } else {
        state.position.column = column;
    }
}
pub(crate) fn reovim_viml_highlight(
    state: &mut State,
    start: Position,
    length: usize,
    group: &'static CStr,
) {
    // SAFETY: `State` is only constructed via `reovim_viml_init`, which guarantees
    // `state.colors` is null or points to an initialized `Vector<Highlight, 16>`.
    unsafe {
        let colors = state.colors;
        if colors.is_null() || length == 0 {
            return;
        }
        let ordered = (*colors).size == 0 || {
            let last = &*(*colors).items.add((*colors).size - 1);
            last.start.line < start.line || last.end <= start.column
        };
        crate::viml::retired::reovim_viml_check(ordered);
        push(
            colors,
            Highlight {
                start,
                end: start.column.wrapping_add(length),
                group: group.as_ptr().cast(),
            },
        );
    }
}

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
