//! Comment leaders borrow parsed option parts and preserve middle/end/nesting precedence.
use super::*;
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
unsafe fn part(list: *mut *mut u8, buffer: *mut u8, h: &ChangeHost) {
    unsafe {
        crate::options::reovim_copy_option_part(
            list,
            buffer,
            50,
            c",".as_ptr().cast_mut().cast(),
            h.options,
        );
    }
}
unsafe fn split(buffer: *mut u8) -> Option<*mut u8> {
    unsafe {
        let bytes = CStr::from_ptr(buffer.cast()).to_bytes();
        let index = bytes.iter().position(|c| *c == b':')?;
        *buffer.add(index) = 0;
        Some(buffer.add(index + 1))
    }
}
/// # Safety
/// Line/options are terminated; flags, when non-NULL, receives a borrowed pointer into the live comments option.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_change_leader_length(
    line: *mut u8,
    flags: *mut *mut u8,
    backward: bool,
    space: bool,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut got = false;
        let mut buffer = [0u8; 50];
        let mut middle = 0;
        let mut saved = ptr::null_mut();
        let mut result = 0;
        let mut i = 0usize;
        while white(*line.add(i)) {
            i += 1;
        }
        while *line.add(i) != 0 {
            let mut found = false;
            let mut list = *field::<*mut u8>(current(h), h.comments);
            while *list != 0 {
                if !got && !flags.is_null() {
                    *flags = list;
                }
                let previous = list;
                part(&mut list, buffer.as_mut_ptr(), h);
                let Some(mut string) = split(buffer.as_mut_ptr()) else {
                    continue;
                };
                let option = CStr::from_ptr(buffer.as_ptr().cast()).to_bytes();
                if middle != 0 && !option.contains(&b'm') && !option.contains(&b'e') {
                    break;
                }
                if got && !option.contains(&b'n') {
                    continue;
                }
                if backward && option.contains(&b'O') {
                    continue;
                }
                if white(*string) {
                    if i == 0 || !white(*line.add(i - 1)) {
                        continue;
                    }
                    while white(*string) {
                        string = string.add(1);
                    }
                }
                let mut j = 0;
                while *string.add(j) != 0 && *string.add(j) == *line.add(i + j) {
                    j += 1;
                }
                if *string.add(j) != 0 {
                    continue;
                }
                if option.contains(&b'b') && !white(*line.add(i + j)) && *line.add(i + j) != 0 {
                    continue;
                }
                if option.contains(&b'm') {
                    if middle == 0 {
                        middle = j;
                        saved = previous;
                    }
                    continue;
                }
                if middle != 0 && j > middle {
                    middle = 0;
                }
                if middle == 0 {
                    i += j;
                }
                found = true;
                break;
            }
            if middle != 0 {
                if !got && !flags.is_null() {
                    *flags = saved;
                }
                i += middle;
                found = true;
            }
            if !found {
                break;
            }
            result = i as i32;
            while white(*line.add(i)) {
                i += 1;
            }
            if space {
                result = i as i32;
            }
            got = true;
            if !CStr::from_ptr(buffer.as_ptr().cast())
                .to_bytes()
                .contains(&b'n')
            {
                break;
            }
        }
        result
    }
}
/// # Safety
/// Line/comments option obey Native validation. flags receives only an option-owned pointer, never a local part.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_change_last_leader(
    line: *mut u8,
    flags: *mut *mut u8,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut result = -1;
        let mut lower = 0;
        let mut buffer = [0u8; 50];
        let mut i = string_len(line) as i32;
        loop {
            i -= 1;
            if i < lower {
                break;
            }
            let mut found = false;
            let mut leader = ptr::null_mut();
            let mut matched_flags = ptr::null_mut();
            let mut list = *field::<*mut u8>(current(h), h.comments);
            while *list != 0 {
                let previous = list;
                part(&mut list, buffer.as_mut_ptr(), h);
                let Some(mut string) = split(buffer.as_mut_ptr()) else {
                    continue;
                };
                leader = string;
                let option = CStr::from_ptr(buffer.as_ptr().cast()).to_bytes();
                if white(*string) {
                    if i == 0 || !white(*line.add((i - 1) as usize)) {
                        continue;
                    }
                    while white(*string) {
                        string = string.add(1);
                    }
                }
                let mut j = 0usize;
                while *string.add(j) != 0 && *string.add(j) == *line.add(i as usize + j) {
                    j += 1;
                }
                if *string.add(j) != 0 {
                    continue;
                }
                if option.contains(&b'b')
                    && !white(*line.add(i as usize + j))
                    && *line.add(i as usize + j) != 0
                {
                    continue;
                }
                if option.contains(&b'm') {
                    let mut j = 0;
                    while j <= i && white(*line.add(j as usize)) {
                        j += 1;
                    }
                    if j < i {
                        continue;
                    }
                }
                found = true;
                if !flags.is_null() {
                    *flags = previous;
                }
                matched_flags = previous;
                break;
            }
            if found {
                result = i;
                if CStr::from_ptr(buffer.as_ptr().cast())
                    .to_bytes()
                    .contains(&b'n')
                {
                    continue;
                }
                lower = i;
                while white(*leader) {
                    leader = leader.add(1);
                }
                let first = CStr::from_ptr(leader.cast()).to_bytes();
                let len1 = first.len() as i32;
                let mut other = [0u8; 50];
                let mut list = *field::<*mut u8>(current(h), h.comments);
                while *list != 0 {
                    let previous = list;
                    part(&mut list, other.as_mut_ptr(), h);
                    if previous == matched_flags {
                        continue;
                    }
                    // The Native option validator guarantees ':' in every other part.
                    let mut string = split(other.as_mut_ptr()).unwrap();
                    while white(*string) {
                        string = string.add(1);
                    }
                    let bytes = CStr::from_ptr(string.cast()).to_bytes();
                    let len2 = bytes.len() as i32;
                    if len2 == 0 {
                        continue;
                    }
                    let mut offset = len2.min(i);
                    while offset > 0 && offset + len1 > len2 {
                        offset -= 1;
                        let n = (len2 - offset) as usize;
                        if first.get(..n) == Some(&bytes[offset as usize..]) {
                            lower = lower.min(i - offset);
                        }
                    }
                }
            }
        }
        result
    }
}
