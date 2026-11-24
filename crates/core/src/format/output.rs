//! Vim formatting owns parsing, argument selection and output placement in Rust.
//! Native services extract ABI-specific va_list values and format platform floats/pointers.
use crate::{
    value::mbyte::MbyteHost,
    value::{Value, ValueHost, expression::text::TextHost},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub union Argument {
    pub signed: i64,
    pub unsigned: u64,
    pub float: f64,
    pub pointer: *const c_void,
}
#[repr(C)]
pub struct FormatHost {
    pub text: *const TextHost,
    pub values: *const ValueHost,
    pub mbyte: *const MbyteHost,
    pub read: unsafe extern "C" fn(*mut c_void, i32) -> Argument,
    pub reset: unsafe extern "C" fn(*mut c_void),
    pub float_format: unsafe extern "C" fn(*mut u8, usize, *const u8, f64) -> i32,
    pub pointer_format: unsafe extern "C" fn(*mut u8, usize, *const c_void) -> i32,
    pub cells: unsafe extern "C" fn(*const u8) -> i32,
    pub error: unsafe extern "C" fn(i32, i32, *const u8),
    pub allocation: *const crate::allocation::AllocationHost,
    pub system_format: unsafe extern "C" fn(*mut u8, usize, *const u8, *mut c_void) -> i32,
}
struct Output {
    buffer: *mut u8,
    capacity: usize,
    length: usize,
    available: bool,
}
impl Output {
    unsafe fn bytes(&mut self, source: *const u8, length: usize) {
        unsafe {
            if self.available {
                let space = self.capacity - self.length;
                ptr::copy(source, self.buffer.add(self.length), length.min(space));
                self.available = length < space;
            }
            self.length = self.length.wrapping_add(length);
        }
    }
    unsafe fn padding(&mut self, byte: u8, length: usize) {
        unsafe {
            if self.available {
                let space = self.capacity - self.length;
                self.buffer
                    .add(self.length)
                    .write_bytes(byte, length.min(space));
                self.available = length < space;
            }
            self.length = self.length.wrapping_add(length);
        }
    }
}
struct Arguments<'a> {
    host: &'a FormatHost,
    context: *mut c_void,
    types: *mut *const u8,
    index: i32,
    current: i32,
    format: *const u8,
    values: *mut Value,
}
impl Arguments<'_> {
    unsafe fn select(&mut self) {
        unsafe {
            if self.current + 1 == self.index {
                self.current += 1;
                self.index += 1;
                return;
            }
            let minimum = if self.current >= self.index {
                (self.host.reset)(self.context);
                0
            } else {
                self.current
            };
            self.current = minimum;
            while self.current < self.index - 1 {
                if self.types.is_null() || (*self.types.add(self.current as usize)).is_null() {
                    (self.host.error)(0, self.current, self.format);
                    return;
                }
                let kind =
                    crate::format::reovim_text_format_type(*self.types.add(self.current as usize));
                if !matches!(kind, -1 | 9) {
                    (self.host.read)(self.context, kind);
                }
                self.current += 1;
            }
            self.current += 1;
            self.index += 1;
        }
    }
    unsafe fn read(&mut self, kind: i32) -> Argument {
        unsafe {
            self.select();
            (self.host.read)(self.context, kind)
        }
    }
    unsafe fn number(&mut self, kind: i32) -> i64 {
        unsafe {
            if !self.values.is_null() {
                crate::value::expression::text::reovim_tv_nr(
                    self.host.text,
                    self.values,
                    &mut self.index,
                )
            } else {
                self.read(kind).signed
            }
        }
    }
    unsafe fn unsigned(&mut self, kind: i32) -> u64 {
        unsafe {
            if !self.values.is_null() {
                crate::value::expression::text::reovim_tv_nr(
                    self.host.text,
                    self.values,
                    &mut self.index,
                ) as u64
            } else {
                self.read(kind).unsigned
            }
        }
    }
    unsafe fn string(&mut self, owned: *mut *mut u8) -> *const u8 {
        unsafe {
            if !self.values.is_null() {
                crate::value::expression::text::reovim_tv_str(
                    self.host.text,
                    self.values,
                    &mut self.index,
                    owned,
                )
            } else {
                self.read(11).pointer.cast()
            }
        }
    }
    unsafe fn pointer(&mut self) -> *const c_void {
        unsafe {
            if !self.values.is_null() {
                crate::value::expression::text::reovim_tv_ptr(
                    self.host.text,
                    self.values,
                    &mut self.index,
                )
            } else {
                self.read(8).pointer
            }
        }
    }
    unsafe fn float(&mut self) -> f64 {
        unsafe {
            if !self.values.is_null() {
                crate::value::expression::text::reovim_tv_float(
                    self.host.text,
                    self.values,
                    &mut self.index,
                )
            } else {
                self.read(12).float
            }
        }
    }
}
unsafe fn unsigned_field(
    h: &FormatHost,
    start: *const u8,
    cursor: *mut *const u8,
    values: bool,
) -> Option<usize> {
    unsafe {
        let mut value = 0;
        if crate::format::reovim_text_format_uint(cursor, &mut value, 1048576, values) == 0 {
            crate::value::expression::text::reovim_format_overflow_error(h.text, start);
            None
        } else {
            Some(value as usize)
        }
    }
}
#[inline]
fn digits<const BASE: u64>(mut number: u64, uppercase: bool, buffer: &mut [u8]) -> usize {
    let alphabet = if uppercase {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    };
    let mut reversed = [0u8; 64];
    let mut length = 0;
    loop {
        reversed[length] = alphabet[(number % BASE) as usize];
        length += 1;
        number /= BASE;
        if number == 0 {
            break;
        }
    }
    for i in 0..length {
        buffer[i] = reversed[length - i - 1];
    }
    length
}
unsafe fn remove_byte(buffer: *mut u8, length: &mut usize, index: usize) {
    unsafe {
        ptr::copy(buffer.add(index + 1), buffer.add(index), *length - index);
        *length -= 1;
    }
}
/// # Safety
/// Host services, native values and va_list context obey their C contracts.
/// Destination can be NULL only when capacity is zero. Source strings retain C lifetimes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_vsnprintf_typval(
    buffer: *mut u8,
    capacity: usize,
    format: *const u8,
    context: *mut c_void,
    values: *mut Value,
    host: *const FormatHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut types = ptr::null_mut();
        let mut positional = 0;
        if crate::value::expression::text::reovim_parse_fmt_types(
            h.text,
            &mut types,
            &mut positional,
            format,
            values,
        ) == 0
        {
            return 0;
        }
        let mut output = Output {
            buffer,
            capacity,
            length: 0,
            available: capacity != 0,
        };
        let mut args = Arguments {
            host: h,
            context,
            types,
            index: 1,
            current: 0,
            format,
            values,
        };
        let mut p = if format.is_null() {
            c"".as_ptr().cast()
        } else {
            format
        };
        let typed = !values.is_null();
        let format_result = (|| -> bool {
            while *p != 0 {
                if *p != b'%' {
                    let begin = p;
                    p = p.add(1);
                    while !matches!(*p, 0 | b'%') {
                        p = p.add(1);
                    }
                    output.bytes(begin, p.offset_from(begin) as usize);
                    continue;
                }
                let mut width = 0usize;
                let mut precision = 0usize;
                let mut zero = false;
                let mut specified = false;
                let mut left = false;
                let mut alternate = false;
                let mut force = false;
                let mut space = true;
                let mut modifier = 0u8;
                let mut temporary = [0u8; 350];
                let mut owned = ptr::null_mut();
                let mut position = -1;
                let mut zeros = 0usize;
                let mut insertion = 0usize;
                p = p.add(1);
                let mut look = p;
                while (*look).is_ascii_digit() {
                    look = look.add(1);
                }
                if *look == b'$' {
                    let Some(value) = unsigned_field(h, p, &mut p, typed) else {
                        return false;
                    };
                    position = value as i32;
                    p = p.add(1);
                }
                loop {
                    match *p {
                        b'0' => zero = true,
                        b'-' => left = true,
                        b'+' => {
                            force = true;
                            space = false;
                        }
                        b' ' => force = true,
                        b'#' => alternate = true,
                        b'\'' => {}
                        _ => break,
                    }
                    p = p.add(1);
                }
                if *p == b'*' {
                    let start = p.add(1);
                    p = p.add(1);
                    if (*p).is_ascii_digit() {
                        let Some(value) = unsigned_field(h, start, &mut p, typed) else {
                            return false;
                        };
                        args.index = value as i32;
                        p = p.add(1);
                    }
                    let mut value = args.number(0) as i32;
                    if value > 1048576 {
                        if typed {
                            crate::value::expression::text::reovim_format_overflow_error(
                                h.text, start,
                            );
                            return false;
                        }
                        value = 1048576;
                    }
                    if value >= 0 {
                        width = value as usize;
                    } else {
                        width = value.unsigned_abs() as usize;
                        left = true;
                    }
                } else if (*p).is_ascii_digit() {
                    let Some(value) = unsigned_field(h, p, &mut p, typed) else {
                        return false;
                    };
                    width = value;
                }
                if *p == b'.' {
                    p = p.add(1);
                    specified = true;
                    if (*p).is_ascii_digit() {
                        let Some(value) = unsigned_field(h, p, &mut p, typed) else {
                            return false;
                        };
                        precision = value;
                    } else if *p == b'*' {
                        let start = p;
                        p = p.add(1);
                        if (*p).is_ascii_digit() {
                            let Some(value) = unsigned_field(h, start, &mut p, typed) else {
                                return false;
                            };
                            args.index = value as i32;
                            p = p.add(1);
                        }
                        let mut value = args.number(0) as i32;
                        if value > 1048576 {
                            if typed {
                                crate::value::expression::text::reovim_format_overflow_error(
                                    h.text, start,
                                );
                                return false;
                            }
                            value = 1048576;
                        }
                        if value >= 0 {
                            precision = value as usize;
                        } else {
                            specified = false;
                            precision = 0;
                        }
                    }
                }
                if matches!(*p, b'h' | b'l' | b'z') {
                    modifier = *p;
                    p = p.add(1);
                    if modifier == b'l' && *p == b'l' {
                        modifier = b'L';
                        p = p.add(1);
                    }
                }
                let mut spec = *p;
                match spec {
                    b'i' => spec = b'd',
                    b'D' => {
                        spec = b'd';
                        modifier = b'l';
                    }
                    b'U' => {
                        spec = b'u';
                        modifier = b'l';
                    }
                    b'O' => {
                        spec = b'o';
                        modifier = b'l';
                    }
                    _ => {}
                }
                if typed && modifier == 0 && matches!(spec, b'd' | b'u' | b'o' | b'x' | b'X') {
                    modifier = b'L';
                }
                if position != -1 {
                    args.index = position;
                }
                let mut text = ptr::null();
                let mut length;
                match spec {
                    b'%' | b'c' | b's' | b'S' => {
                        length = 1;
                        match spec {
                            b'%' => text = p,
                            b'c' => {
                                temporary[0] = args.number(0) as u8;
                            }
                            _ => {
                                text = args.string(&mut owned);
                                if text.is_null() {
                                    text = c"[NULL]".as_ptr().cast();
                                    length = 6;
                                } else if !specified {
                                    length = CStr::from_ptr(text.cast()).count_bytes();
                                } else {
                                    length = 0;
                                    while length < precision.min(0x7fffffff)
                                        && *text.add(length) != 0
                                    {
                                        length += 1;
                                    }
                                }
                                if spec == b'S' {
                                    let mut cells = 0usize;
                                    let mut cursor = text;
                                    while *cursor != 0 {
                                        let cell = (h.cells)(cursor) as usize;
                                        if specified && cells.wrapping_add(cell) > precision {
                                            break;
                                        }
                                        cells = cells.wrapping_add(cell);
                                        cursor = cursor.add(crate::grapheme::reovim_utfc_ptr2len(
                                            cursor,
                                            (*h.mbyte).compose,
                                        )
                                            as usize);
                                    }
                                    length = cursor.offset_from(text) as usize;
                                    if width != 0 {
                                        width = width.wrapping_add(length.wrapping_sub(cells));
                                    }
                                }
                            }
                        }
                    }
                    b'd' | b'u' | b'b' | b'B' | b'o' | b'x' | b'X' | b'p' => {
                        let mut signed = 0i64;
                        let mut unsigned = 0u64;
                        let mut pointer = ptr::null();

                        let sign = if spec == b'p' {
                            pointer = args.pointer();
                            i32::from(!pointer.is_null())
                        } else if matches!(spec, b'b' | b'B') {
                            unsigned = args.unsigned(6);
                            i32::from(unsigned != 0)
                        } else if spec == b'd' {
                            signed = match modifier {
                                0 => args.number(0) as i32 as i64,
                                b'h' => args.number(0) as i16 as i64,
                                b'l' => args.number(1) as core::ffi::c_long as i64,
                                b'L' => args.number(2),
                                b'z' => args.number(3) as isize as i64,
                                _ => 0,
                            };
                            if signed > 0 {
                                1
                            } else if signed < 0 {
                                -1
                            } else {
                                0
                            }
                        } else {
                            unsigned = match modifier {
                                0 => args.unsigned(4) as u32 as u64,
                                b'h' => args.unsigned(4) as u16 as u64,
                                b'l' => args.unsigned(5) as core::ffi::c_ulong as u64,
                                b'L' => args.unsigned(6),
                                b'z' => args.unsigned(7) as usize as u64,
                                _ => 0,
                            };
                            i32::from(unsigned != 0)
                        };
                        length = 0;
                        if specified {
                            zero = false;
                        }
                        if spec == b'd' {
                            if force && sign >= 0 {
                                temporary[length] = if space { b' ' } else { b'+' };
                                length += 1;
                            }
                        } else if alternate
                            && sign != 0
                            && matches!(spec, b'x' | b'X' | b'b' | b'B')
                        {
                            temporary[0] = b'0';
                            temporary[1] = spec;
                            length = 2;
                        }
                        insertion = length;
                        if !specified {
                            precision = 1;
                        }
                        if precision != 0 || sign != 0 {
                            if spec == b'p' {
                                length += (h.pointer_format)(
                                    temporary.as_mut_ptr().add(length),
                                    temporary.len() - length,
                                    pointer,
                                ) as usize;
                            } else if spec == b'd' {
                                if signed < 0 {
                                    temporary[length] = b'-';
                                    length += 1;
                                }
                                length += digits::<10>(
                                    signed.unsigned_abs(),
                                    false,
                                    &mut temporary[length..],
                                );
                            } else if matches!(spec, b'b' | b'B') {
                                if unsigned != 0 {
                                    length +=
                                        digits::<2>(unsigned, false, &mut temporary[length..]);
                                }
                            } else {
                                length += match spec {
                                    b'o' => digits::<8>(unsigned, false, &mut temporary[length..]),
                                    b'x' | b'X' => digits::<16>(
                                        unsigned,
                                        spec == b'X',
                                        &mut temporary[length..],
                                    ),
                                    _ => digits::<10>(unsigned, false, &mut temporary[length..]),
                                };
                            }
                            if insertion < length && temporary[insertion] == b'-' {
                                insertion += 1;
                            }
                            if insertion + 1 < length
                                && temporary[insertion] == b'0'
                                && matches!(temporary[insertion + 1], b'x' | b'X' | b'b' | b'B')
                            {
                                insertion += 2;
                            }
                        }
                        let count = length - insertion;
                        if alternate
                            && spec == b'o'
                            && !(insertion < length && temporary[insertion] == b'0')
                            && (!specified || precision < count + 1)
                        {
                            precision = count + 1;
                        }
                        if count < precision {
                            zeros = precision - count;
                        }
                        if !left && zero {
                            let padding = width.wrapping_sub(length + zeros) as i32;
                            if padding > 0 {
                                zeros += padding as usize;
                            }
                        }
                    }
                    b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => {
                        let value = args.float();
                        let absolute = if value < 0.0 { -value } else { value };
                        let remove = matches!(spec, b'g' | b'G');
                        if remove {
                            spec = if (0.001..10000000.0).contains(&absolute) || absolute == 0.0 {
                                if spec == b'G' { b'F' } else { b'f' }
                            } else if spec == b'g' {
                                b'e'
                            } else {
                                b'E'
                            };
                        }
                        if value.is_infinite()
                            || (matches!(spec, b'f' | b'F') && absolute > 1.0e307)
                        {
                            let infinity = crate::format::reovim_text_infinity(
                                value > 0.0,
                                spec as core::ffi::c_char,
                                force as i32,
                                space as i32,
                            )
                            .cast::<u8>();
                            length = CStr::from_ptr(infinity.cast()).count_bytes();
                            ptr::copy_nonoverlapping(infinity, temporary.as_mut_ptr(), length + 1);
                            zero = false;
                        } else if value.is_nan() {
                            temporary[..3].copy_from_slice(if spec.is_ascii_uppercase() {
                                b"NAN"
                            } else {
                                b"nan"
                            });
                            length = 3;
                            zero = false;
                        } else {
                            let mut fmt = [0u8; 40];
                            fmt[0] = b'%';
                            let mut n = 1;
                            if force {
                                fmt[n] = if space { b' ' } else { b'+' };
                                n += 1;
                            }
                            if specified {
                                let mut maximum = 340usize;
                                if matches!(spec, b'f' | b'F') && absolute > 1.0 {
                                    maximum -= absolute.log10() as usize;
                                }
                                precision = precision.min(maximum);
                                fmt[n] = b'.';
                                n += 1;
                                n += digits::<10>(precision as u64, false, &mut fmt[n..]);
                            }
                            fmt[n] = if spec == b'F' { b'f' } else { spec };
                            fmt[n + 1] = 0;
                            length = (h.float_format)(
                                temporary.as_mut_ptr(),
                                temporary.len(),
                                fmt.as_ptr(),
                                value,
                            ) as usize;
                            if remove {
                                let mut end = if matches!(spec, b'f' | b'F') {
                                    Some(length - 1)
                                } else {
                                    temporary[..length]
                                        .iter()
                                        .position(|&byte| {
                                            byte == if spec == b'e' { b'e' } else { b'E' }
                                        })
                                        .map(|exponent| {
                                            if temporary[exponent + 1] == b'+' {
                                                remove_byte(
                                                    temporary.as_mut_ptr(),
                                                    &mut length,
                                                    exponent + 1,
                                                );
                                            }
                                            let index = exponent
                                                + if temporary[exponent + 1] == b'-' {
                                                    2
                                                } else {
                                                    1
                                                };
                                            while temporary[index] == b'0' {
                                                remove_byte(
                                                    temporary.as_mut_ptr(),
                                                    &mut length,
                                                    index,
                                                );
                                            }
                                            exponent - 1
                                        })
                                };
                                if !specified && let Some(ref mut end) = end {
                                    while *end > 2
                                        && temporary[*end] == b'0'
                                        && temporary[*end - 1] != b'.'
                                    {
                                        remove_byte(temporary.as_mut_ptr(), &mut length, *end);
                                        *end -= 1;
                                    }
                                }
                            } else if let Some(exponent) = temporary[..length]
                                .iter()
                                .position(|&byte| byte == if spec == b'e' { b'e' } else { b'E' })
                                && matches!(temporary[exponent + 1], b'+' | b'-')
                                && temporary[exponent + 2] == b'0'
                                && temporary[exponent + 3].is_ascii_digit()
                                && temporary[exponent + 4].is_ascii_digit()
                            {
                                remove_byte(temporary.as_mut_ptr(), &mut length, exponent + 2);
                            }
                        }
                        if zero && width > length && (temporary[0] == b'-' || force) {
                            zeros = width - length;
                            insertion = 1;
                        }
                    }
                    _ => {
                        zero = false;
                        left = true;
                        width = 0;
                        text = p;
                        length = usize::from(*p != 0);
                    }
                }
                if text.is_null() {
                    text = temporary.as_ptr();
                }
                if *p != 0 {
                    p = p.add(1);
                }
                if !left && width > length + zeros {
                    output.padding(if zero { b'0' } else { b' ' }, width - length - zeros);
                }
                if zeros == 0 {
                    insertion = 0;
                } else {
                    if insertion != 0 {
                        output.bytes(text, insertion);
                    }
                    output.padding(b'0', zeros);
                }
                if length > insertion {
                    output.bytes(text.add(insertion), length - insertion);
                }
                if left && width > length + zeros {
                    output.padding(b' ', width - length - zeros);
                }
                ((*h.values).free)(owned.cast());
            }
            true
        })();
        if format_result {
            if capacity > 0 {
                *buffer.add(output.length.min(capacity - 1)) = 0;
            }
            if typed
                && (*values.add(if positional != 0 {
                    positional as usize
                } else {
                    (args.index - 1) as usize
                }))
                .kind
                    != 0
            {
                (h.error)(1, 0, format);
            }
        }
        ((*h.values).free)(types.cast());
        output.length as i32
    }
}

/// # Safety
/// The native va_list context, selected indexes and type pointers are initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_format_select(
    context: *mut c_void,
    types: *mut *const u8,
    index: *mut i32,
    current: *mut i32,
    format: *const u8,
    host: *const FormatHost,
) {
    unsafe {
        let mut arguments = Arguments {
            host: &*host,
            context,
            types,
            index: *index,
            current: *current,
            format,
            values: ptr::null_mut(),
        };
        arguments.select();
        *index = arguments.index;
        *current = arguments.current;
    }
}

#[repr(C)]
pub struct Builder {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut u8,
}
/// # Safety
/// Builder, format and native va_list context are valid and exclusively mutable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_kv_do_printf(
    builder: *mut Builder,
    format: *const u8,
    context: *mut c_void,
    host: *const FormatHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let remaining = (*builder).capacity - (*builder).size;
        let destination = if (*builder).items.is_null() {
            ptr::null_mut()
        } else {
            (*builder).items.add((*builder).size)
        };
        let mut printed = (h.system_format)(destination, remaining, format, context);
        if printed < 0 {
            return -1;
        }
        if printed as usize >= remaining {
            let needed = (*builder)
                .size
                .wrapping_add(printed as usize)
                .wrapping_add(1);
            if (*builder).capacity < needed {
                let mut capacity = needed.wrapping_sub(1);
                for shift in [1, 2, 4, 8, 16] {
                    capacity |= capacity >> shift;
                }
                capacity = capacity.wrapping_add(1);
                (*builder).capacity = capacity;
                (*builder).items =
                    ((*(*h.values).array).realloc)((*builder).items.cast(), capacity).cast();
            }
            (h.reset)(context);
            printed = (h.system_format)(
                (*builder).items.add((*builder).size),
                (*builder).capacity - (*builder).size,
                format,
                context,
            );
            if printed < 0 {
                return -1;
            }
        }
        (*builder).size += printed as usize;
        printed
    }
}
/// # Safety
/// Arena and native argument context obey their ownership and va_list contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_arena_printf(
    arena: *mut crate::allocation::Arena,
    format: *const u8,
    context: *mut c_void,
    host: *const FormatHost,
) -> crate::decoration::ApiString {
    unsafe {
        let h = &*host;
        let mut remaining = 0;
        let mut buffer = ptr::null_mut();
        if !arena.is_null() {
            if (*arena).block.is_null() {
                crate::allocation::reovim_arena_alloc_block(arena, h.allocation);
            }
            remaining = (*arena).size - (*arena).position;
            buffer = (*arena).block.add((*arena).position);
        }
        let mut printed = (h.system_format)(buffer, remaining, format, context);
        if printed < 0 {
            return crate::decoration::ApiString {
                data: ptr::null_mut(),
                size: 0,
            };
        }
        if printed as usize >= remaining {
            buffer = crate::allocation::reovim_arena_alloc(
                arena,
                printed as usize + 1,
                false,
                h.allocation,
            )
            .cast();
            (h.reset)(context);
            printed = (h.system_format)(buffer, printed as usize + 1, format, context);
            if printed < 0 {
                return crate::decoration::ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                };
            }
        } else {
            (*arena).position += printed as usize + 1;
        }
        crate::decoration::ApiString {
            data: buffer,
            size: printed as usize,
        }
    }
}

pub(crate) unsafe fn kv_push_bytes(builder: *mut Builder, bytes: &[u8]) -> i32 {
    unsafe {
        let len = bytes.len();
        let remaining = (*builder).capacity.saturating_sub((*builder).size);
        if len >= remaining {
            let needed = (*builder).size.wrapping_add(len).wrapping_add(1);
            if (*builder).capacity < needed {
                let mut capacity = needed.wrapping_sub(1);
                for shift in [1, 2, 4, 8, 16] {
                    capacity |= capacity >> shift;
                }
                capacity = capacity.wrapping_add(1);
                (*builder).capacity = capacity;
                (*builder).items =
                    crate::allocation::xrealloc((*builder).items.cast(), capacity).cast();
            }
        }
        let dst = (*builder).items.add((*builder).size);
        if len > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, len);
        }
        *dst.add(len) = 0;
        (*builder).size += len;
        len as i32
    }
}

pub(crate) unsafe fn kv_push_fmt(builder: *mut Builder, args: core::fmt::Arguments<'_>) -> i32 {
    let text = std::fmt::format(args);
    unsafe { kv_push_bytes(builder, text.as_bytes()) }
}

pub(crate) unsafe fn arena_push_bytes(
    arena: *mut crate::allocation::Arena,
    bytes: &[u8],
) -> crate::decoration::ApiString {
    unsafe extern "C" {
        static reovim_allocation_host: crate::allocation::AllocationHost;
    }
    unsafe {
        let len = bytes.len();
        let buffer = crate::allocation::reovim_arena_alloc(
            arena,
            len + 1,
            false,
            &raw const reovim_allocation_host,
        )
        .cast::<u8>();
        if len > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, len);
        }
        *buffer.add(len) = 0;
        crate::decoration::ApiString {
            data: buffer,
            size: len,
        }
    }
}

pub(crate) unsafe fn arena_push_fmt(
    arena: *mut crate::allocation::Arena,
    args: core::fmt::Arguments<'_>,
) -> crate::decoration::ApiString {
    let text = std::fmt::format(args);
    unsafe { arena_push_bytes(arena, text.as_bytes()) }
}
/// # Safety
/// Buffer has a terminated prefix and obeys the same formatting contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_snprintf_add(
    buffer: *mut u8,
    capacity: usize,
    format: *const u8,
    context: *mut c_void,
    host: *const FormatHost,
) -> i32 {
    unsafe {
        let length = CStr::from_ptr(buffer.cast()).count_bytes();
        reovim_vsnprintf_typval(
            buffer.add(length),
            capacity.saturating_sub(length),
            format,
            context,
            ptr::null_mut(),
            host,
        )
    }
}
/// # Safety
/// Output has capacity bytes, and the Native va_list context is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_snprintf_safelen(
    buffer: *mut u8,
    capacity: usize,
    format: *const u8,
    context: *mut c_void,
    host: *const FormatHost,
) -> usize {
    unsafe {
        if capacity == 0 {
            return 0;
        }
        let printed =
            reovim_vsnprintf_typval(buffer, capacity, format, context, ptr::null_mut(), host);
        if printed < 0 {
            *buffer = 0;
            0
        } else {
            (printed as usize).min(capacity - 1)
        }
    }
}

crate::foundations::layout!(
    reovim_foundations_format_output_layout,
    Argument {
        signed,
        unsigned,
        float,
        pointer
    },
    FormatHost {
        text,
        values,
        mbyte,
        read,
        reset,
        float_format,
        pointer_format,
        cells,
        error,
        allocation,
        system_format
    },
    Builder {
        size,
        capacity,
        items
    }
);
