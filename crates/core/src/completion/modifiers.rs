//! User-command modifier serialization with Native masks and borrowed state.
use super::*;
#[repr(C)]
pub struct CommandModifiers {
    pub flags: i32,
    pub split: i32,
    pub tab: i32,
    pub verbose: i32,
}
#[repr(C)]
pub struct ModifierHost {
    pub window_owner: *const crate::value::window::WindowHost,
    pub flags: [i32; 14],
    pub splits: [i32; 6],
}
struct Cursor {
    output: *mut u8,
    position: usize,
}
impl Cursor {
    unsafe fn new(output: *mut u8) -> Self {
        let position = if output.is_null() {
            0
        } else {
            unsafe { bytes(output).len() }
        };
        Self { output, position }
    }
    unsafe fn append(&mut self, text: &[u8], multiple: &mut bool) -> usize {
        let length = text.len() + usize::from(*multiple);
        if !self.output.is_null() {
            unsafe {
                if *multiple {
                    *self.output.add(self.position) = b' ';
                    self.position += 1;
                }
                ptr::copy_nonoverlapping(text.as_ptr(), self.output.add(self.position), text.len());
                self.position += text.len();
                *self.output.add(self.position) = 0;
            }
        }
        *multiple = true;
        length
    }
    unsafe fn numbered(&mut self, number: i32, suffix: &[u8], multiple: &mut bool) -> usize {
        // Callers subtract one from a strictly positive i32; ten digits suffice.
        let mut digits = [0u8; 10];
        let mut start = digits.len();
        let mut number = number as u32;
        loop {
            start -= 1;
            digits[start] = b'0' + (number % 10) as u8;
            number /= 10;
            if number == 0 {
                break;
            }
        }
        let mut text = [0u8; 20];
        let count = digits.len() - start;
        text[..count].copy_from_slice(&digits[start..]);
        text[count..count + suffix.len()].copy_from_slice(suffix);
        unsafe { self.append(&text[..count + suffix.len()], multiple) }
    }
    unsafe fn window(
        &mut self,
        state: &CommandModifiers,
        multiple: &mut bool,
        host: &ModifierHost,
    ) -> usize {
        let mut length = 0;
        for (mask, text) in
            host.splits[..3]
                .iter()
                .zip([b"aboveleft".as_slice(), b"belowright", b"botright"])
        {
            if state.split & mask != 0 {
                length += unsafe { self.append(text, multiple) };
            }
        }
        if state.tab > 0 {
            let number = state.tab - 1;
            length += unsafe {
                if number == host.current_tab_index() {
                    self.append(b"tab", multiple)
                } else {
                    self.numbered(number, b"tab", multiple)
                }
            };
        }
        for (mask, text) in
            host.splits[3..]
                .iter()
                .zip([b"topleft".as_slice(), b"vertical", b"horizontal"])
        {
            if state.split & mask != 0 {
                length += unsafe { self.append(text, multiple) };
            }
        }
        length
    }
}
/// # Safety
/// Output is NULL or a writable NUL string with sufficient capacity; text and flag are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_add_cmd_modifier(
    output: *mut u8,
    text: *const u8,
    multiple: *mut bool,
) -> usize {
    unsafe { Cursor::new(output).append(bytes(text), &mut *multiple) }
}
/// # Safety
/// Output is NULL or a writable NUL string with sufficient capacity; state, flag and host are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_add_win_cmd_modifiers(
    output: *mut u8,
    state: *const CommandModifiers,
    multiple: *mut bool,
    host: *const ModifierHost,
) -> usize {
    unsafe { Cursor::new(output).window(&*state, &mut *multiple, &*host) }
}
/// # Safety
/// Output is NULL or has capacity for all modifier bytes plus the original terminator contract.
/// State and Native masks/services are valid. Quoted output has no trailing NUL, matching C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_uc_mods(
    mut output: *mut u8,
    state: *const CommandModifiers,
    quote: bool,
    host: *const ModifierHost,
) -> usize {
    unsafe {
        let state = &*state;
        let host = &*host;
        if !output.is_null() {
            if quote {
                *output = b'"';
                output = output.add(1);
            }
            *output = 0;
        }
        if state.flags == 0 && state.split == 0 && state.tab <= 0 && state.verbose <= 0 {
            if quote && !output.is_null() {
                *output = b'"';
            }
            return if quote { 2 } else { 0 };
        }
        let mut cursor = Cursor {
            output,
            position: 0,
        };
        let mut multiple = false;
        let mut length = if quote { 2 } else { 0 };
        for (mask, name) in host.flags[..12].iter().zip([
            b"browse".as_slice(),
            b"confirm",
            b"hide",
            b"keepalt",
            b"keepjumps",
            b"keepmarks",
            b"keeppatterns",
            b"lockmarks",
            b"noswapfile",
            b"unsilent",
            b"noautocmd",
            b"sandbox",
        ]) {
            if state.flags & mask != 0 {
                length += cursor.append(name, &mut multiple);
            }
        }
        if state.flags & host.flags[12] != 0 {
            length += cursor.append(
                if state.flags & host.flags[13] != 0 {
                    b"silent!"
                } else {
                    b"silent"
                },
                &mut multiple,
            );
        }
        if state.verbose > 0 {
            let number = state.verbose - 1;
            length += if number == 1 {
                cursor.append(b"verbose", &mut multiple)
            } else {
                cursor.numbered(number, b"verbose", &mut multiple)
            };
        }
        length += cursor.window(state, &mut multiple, host);
        if quote && !output.is_null() {
            *output.add(length - 2) = b'"';
        }
        length
    }
}
crate::foundations::layout!(
    reovim_modifiers_layout,
    CommandModifiers {
        flags,
        split,
        tab,
        verbose
    }
);
crate::foundations::layout!(
    reovim_modifier_host_layout,
    ModifierHost {
        window_owner,
        flags,
        splits
    }
);

impl ModifierHost {
    #[inline]
    pub(crate) unsafe fn current_tab_index(&self) -> i32 {
        unsafe {
            crate::value::window::reovim_tabpage_index(
                *(*self.window_owner).current_tab,
                self.window_owner,
            )
        }
    }
}
