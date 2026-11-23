//! Spell dump traversal, information and replacement share canonical editor owners.
use super::{
    characters,
    dictionary::{self, DictionaryHost},
    language,
    models::{Language, Slang},
    navigation::NavigationHost,
};
use crate::{
    allocation,
    command::{
        printing::{self, PrintingHost},
        ranges::Exarg,
        services::{self, ServiceHost},
    },
    garray::GArray,
    hashtab,
    input::{
        complete::{self, CompleteHost},
        os,
    },
    message::{self, Host as MessageHost},
    options::{self, OptionData, OptionValue},
    screen,
    search::patterns::{self, SearchHost},
    storage::{
        buffer::{self, Host as BufferHost},
        change::{self, ChangeHost},
        memline,
        undo::{self, UndoHost},
    },
    text, text_unicode,
    value::mbyte::Position,
};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
#[repr(C)]
pub struct OutputHost {
    pub navigation: *const NavigationHost,
    pub commands: *const ServiceHost,
    pub messages: *const MessageHost,
    pub completion: *const CompleteHost,
    pub search: *const SearchHost,
    pub changes: *const ChangeHost,
    pub undo: *const UndoHost,
    pub printing: *const PrintingHost,
    pub buffers: *const BufferHost,
    pub option_ids: [i32; 2],
    pub invalid_redraw: i32,
    pub io: *mut u8,
    pub io_capacity: usize,
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> i32;
}
const KEEP: i32 = 1;
const COUNT: i32 = 2;
const ICASE: i32 = 4;
const ONE: i32 = 8;
const ALL: i32 = 16;
unsafe fn nav(h: &OutputHost) -> &NavigationHost {
    unsafe { &*h.navigation }
}
unsafe fn dict(h: &OutputHost) -> &DictionaryHost {
    unsafe { &*(*nav(h).lookup).dictionary }
}
unsafe fn chars(h: &OutputHost) -> &characters::CharacterHost {
    unsafe { &*dict(h).characters }
}
unsafe fn field<T>(p: *mut c_void, off: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(off).cast() }
}
unsafe fn window(h: &OutputHost) -> *mut c_void {
    unsafe { *chars(h).window }
}
unsafe fn cursor(h: &OutputHost) -> *mut Position {
    unsafe { field(window(h), nav(h).offsets[1]) }
}
unsafe fn buffer(h: &OutputHost) -> *mut c_void {
    unsafe { *chars(h).buffer }
}
unsafe fn line_count(h: &OutputHost) -> i32 {
    unsafe { *field(buffer(h), nav(h).offsets[2]) }
}
unsafe fn languages(h: &OutputHost) -> *mut GArray {
    unsafe { field(characters::syntax(chars(h), window(h)), chars(h).offsets[3]) }
}
unsafe fn entry(h: &OutputHost, index: i32) -> *mut Language {
    unsafe { (*languages(h)).data.cast::<Language>().add(index as usize) }
}
unsafe fn case_equal(h: &OutputHost, a: *const u8, b: *const u8, n: usize) -> bool {
    unsafe {
        let c = chars(h);
        text_unicode::reovim_text_utf_compare(a, b, n, n, c.folding, c.decomposition) == 0
    }
}
unsafe fn append(h: &OutputHost, n: i32, p: *mut u8) {
    unsafe {
        memline::reovim_ml_append_current(n, p, 0, 0, nav(h).lines);
    }
}
unsafe fn format(h: &OutputHost, parts: &[*const u8]) {
    unsafe {
        language::join(h.io, h.io_capacity, parts);
    }
}
// Keep the Native argument boundary without an extra one-use context type.
#[allow(clippy::too_many_arguments)]
unsafe fn word(
    h: &OutputHost,
    lang: *mut Slang,
    input: *mut u8,
    pattern: *mut u8,
    direction: *mut i32,
    dumpflags: i32,
    wordflags: i32,
    n: i32,
) {
    unsafe {
        let c = chars(h);
        let mut fixed = [0u8; 254];
        let mut tagged = [0u8; 264];
        let mut keep = false;
        let mut flags = wordflags;
        if dumpflags & ONE != 0 {
            flags |= 2;
        }
        if dumpflags & ALL != 0 {
            flags |= 4;
        }
        let mut p = if dumpflags & KEEP == 0 && flags & 0xc6 != 0 {
            characters::reovim_spell_make_case(input, fixed.as_mut_ptr(), flags, c);
            fixed.as_mut_ptr()
        } else {
            if dumpflags & KEEP != 0
                && (characters::reovim_spell_caps(input, ptr::null(), c) & 0x80 == 0
                    || flags & 0x40 != 0)
            {
                keep = true;
            }
            input
        };
        let untagged = p;
        if pattern.is_null() {
            if flags & (0x10 | 8 | 1) != 0 || keep {
                let mut len = text::length(p);
                ptr::copy_nonoverlapping(p, tagged.as_mut_ptr(), len);
                tagged[len] = b'/';
                len += 1;
                if keep {
                    tagged[len] = b'=';
                    len += 1;
                }
                if flags & 0x10 != 0 {
                    tagged[len] = b'!';
                    len += 1;
                } else if flags & 8 != 0 {
                    tagged[len] = b'?';
                    len += 1;
                }
                if flags & 1 != 0 {
                    for i in 0..7 {
                        if flags & (0x10000 << i) != 0 {
                            tagged[len] = b'1' + i;
                            len += 1;
                        }
                    }
                }
                tagged[len] = 0;
                p = tagged.as_mut_ptr();
            }
            if dumpflags & COUNT != 0 {
                let table = &mut (*lang).sl_wordcount;
                let item = hashtab::reovim_hash_find(
                    table.array,
                    table.mask,
                    untagged,
                    (*dict(h).hashes).removed,
                );
                let key = (*item).key;
                if !key.is_null() && key != (*dict(h).hashes).removed {
                    let count = *key.sub(2).cast::<u16>();
                    let mut digits = [0u8; 6];
                    let mut at = 5;
                    let mut count = u32::from(count);
                    loop {
                        at -= 1;
                        digits[at] = b'0' + (count % 10) as u8;
                        count /= 10;
                        if count == 0 {
                            break;
                        }
                    }
                    format(
                        h,
                        &[untagged, c"\t".as_ptr().cast(), digits.as_ptr().add(at)],
                    );
                    p = h.io;
                }
            }
            append(h, n, p);
        } else {
            let size = text::length(pattern);
            let equal = if dumpflags & ICASE != 0 {
                case_equal(h, p, pattern, size)
            } else {
                strncmp(p.cast(), pattern.cast(), size) == 0
            };
            if equal
                && complete::reovim_ins_compl_add_infercase(
                    p,
                    text::length(p) as i32,
                    *(*h.completion).ignore_case != 0,
                    ptr::null_mut(),
                    *direction,
                    false,
                    0,
                    h.completion,
                ) == 1
            {
                *direction = 1;
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn prefixes(
    h: &OutputHost,
    lang: *mut Slang,
    input: *mut u8,
    pattern: *mut u8,
    direction: *mut i32,
    dumpflags: i32,
    flags: i32,
    start: i32,
) -> i32 {
    unsafe {
        let mut indices = [0i32; 254];
        let mut current = [0i32; 254];
        let mut prefix = [0u8; 254];
        let mut upper = [0u8; 254];
        let mut n = start;
        let c = crate::render::decode_bounded(input, usize::MAX).unwrap().1;
        let has_upper = characters::capital(chars(h), c) != c;
        if has_upper {
            characters::reovim_spell_onecap(input, upper.as_mut_ptr(), true, chars(h));
        }
        let bytes = (*lang).sl_pbyts;
        let next = (*lang).sl_pidxs;
        if !bytes.is_null() {
            let mut depth: i32 = 0;
            current[0] = 1;
            while depth >= 0 && !*nav(h).interrupted {
                let d = depth as usize;
                let mut node = indices[d];
                let length = i32::from(*bytes.add(node as usize));
                if current[d] > length {
                    depth -= 1;
                    os::reovim_line_breakcheck(nav(h).input);
                } else {
                    node += current[d];
                    current[d] += 1;
                    let byte = *bytes.add(node as usize);
                    if byte == 0 {
                        let mut count = 1;
                        while count < length {
                            if *bytes.add((node + count) as usize) != 0 {
                                break;
                            }
                            count += 1;
                        }
                        current[d] += count - 1;
                        let accepted = dictionary::reovim_spell_dictionary_prefix(
                            count,
                            node,
                            flags,
                            input,
                            lang,
                            false,
                            dict(h),
                        );
                        if accepted != 0 {
                            text::reovim_text_strlcpy(prefix.as_mut_ptr().add(d), input, 254 - d);
                            word(
                                h,
                                lang,
                                prefix.as_mut_ptr(),
                                pattern,
                                direction,
                                dumpflags,
                                if accepted & 0x01000000 != 0 {
                                    flags | 8
                                } else {
                                    flags
                                },
                                n,
                            );
                            if n != 0 {
                                n += 1;
                            }
                        }
                        if has_upper {
                            let accepted = dictionary::reovim_spell_dictionary_prefix(
                                count,
                                node,
                                flags,
                                upper.as_mut_ptr(),
                                lang,
                                true,
                                dict(h),
                            );
                            if accepted != 0 {
                                text::reovim_text_strlcpy(
                                    prefix.as_mut_ptr().add(d),
                                    upper.as_ptr(),
                                    254 - d,
                                );
                                word(
                                    h,
                                    lang,
                                    prefix.as_mut_ptr(),
                                    pattern,
                                    direction,
                                    dumpflags,
                                    if accepted & 0x01000000 != 0 {
                                        flags | 8
                                    } else {
                                        flags
                                    },
                                    n,
                                );
                                if n != 0 {
                                    n += 1;
                                }
                            }
                        }
                    } else {
                        prefix[d] = byte;
                        depth += 1;
                        indices[depth as usize] = *next.add(node as usize);
                        current[depth as usize] = 1;
                    }
                }
            }
        }
        n
    }
}
unsafe fn dump(h: &OutputHost, pattern: *mut u8, ignore: i32, direction: *mut i32, initial: i32) {
    unsafe {
        let mut indices = [0i32; 254];
        let mut current = [0i32; 254];
        let mut input = [0u8; 254];
        let mut n = 0;
        let mut regions: *const u8 = ptr::null();
        let mut do_region = true;
        let mut flags = initial;
        if !pattern.is_null() {
            if ignore != 0 {
                flags |= ICASE;
            } else {
                let caps = characters::reovim_spell_caps(pattern, ptr::null(), chars(h));
                if caps == 2 {
                    flags |= ONE;
                } else if caps == 4
                    && text::length(pattern)
                        > characters::advance(chars(h), pattern).offset_from(pattern) as usize
                {
                    flags |= ALL;
                }
            }
        }
        let mut i = 0;
        while i < (*languages(h)).len {
            let p = (*(*entry(h, i)).lp_slang).sl_regions.as_ptr();
            if *p != 0 {
                if regions.is_null() {
                    regions = p;
                } else if strcmp(regions, p) != 0 {
                    do_region = false;
                    break;
                }
            }
            i += 1;
        }
        if do_region && !regions.is_null() && pattern.is_null() {
            format(h, &[c"/regions=".as_ptr().cast(), regions]);
            append(h, n, h.io);
            n += 1;
        } else {
            do_region = false;
        }
        let mut i = 0;
        while i < (*languages(h)).len {
            let lp = entry(h, i);
            let lang = (*lp).lp_slang;
            i += 1;
            if (*lang).sl_fbyts.is_null() {
                continue;
            }
            if pattern.is_null() {
                format(h, &[c"# file: ".as_ptr().cast(), (*lang).sl_fname]);
                append(h, n, h.io);
                n += 1;
            }
            let patlen = if !pattern.is_null() && (*lang).sl_pbyts.is_null() {
                text::length(pattern) as i32
            } else {
                -1
            };
            for round in 1..=2 {
                let (bytes, next) = if round == 1 {
                    flags &= !KEEP;
                    ((*lang).sl_fbyts, (*lang).sl_fidxs)
                } else {
                    flags |= KEEP;
                    ((*lang).sl_kbyts, (*lang).sl_kidxs)
                };
                if bytes.is_null() {
                    continue;
                }
                let mut depth: i32 = 0;
                indices[0] = 0;
                current[0] = 1;
                while depth >= 0
                    && !*nav(h).interrupted
                    && (pattern.is_null()
                        || !complete::tail::reovim_ins_compl_interrupted(h.completion))
                {
                    let d = depth as usize;
                    if current[d] > i32::from(*bytes.add(indices[d] as usize)) {
                        depth -= 1;
                        os::reovim_line_breakcheck(nav(h).input);
                        complete::reovim_ins_compl_check_keys(50, false, h.completion);
                    } else {
                        let node = indices[d] + current[d];
                        current[d] += 1;
                        let code = *bytes.add(node as usize);
                        if code == 0 || depth >= 253 {
                            let mut wordflags = *next.add(node as usize);
                            if (round == 2 || wordflags & 0x80 == 0)
                                && wordflags & 0x200 == 0
                                && (do_region
                                    || wordflags & 1 == 0
                                    || (wordflags as u32 >> 16) & (*lp).lp_region as u32 != 0)
                            {
                                input[d] = 0;
                                if !do_region {
                                    wordflags &= !1;
                                }
                                let prefix = (wordflags as u32 >> 24) as i32;
                                if prefix == 0 || current[d] == 2 {
                                    word(
                                        h,
                                        lang,
                                        input.as_mut_ptr(),
                                        pattern,
                                        direction,
                                        flags,
                                        wordflags,
                                        n,
                                    );
                                    if pattern.is_null() {
                                        n += 1;
                                    }
                                }
                                if prefix != 0 {
                                    n = prefixes(
                                        h,
                                        lang,
                                        input.as_mut_ptr(),
                                        pattern,
                                        direction,
                                        flags,
                                        wordflags,
                                        n,
                                    );
                                }
                            }
                        } else {
                            input[d] = code;
                            depth += 1;
                            indices[depth as usize] = *next.add(node as usize);
                            current[depth as usize] = 1;
                            if depth <= patlen
                                && !case_equal(h, input.as_ptr(), pattern, depth as usize)
                            {
                                depth -= 1;
                            }
                        }
                    }
                }
            }
        }
    }
}
unsafe fn info(h: &OutputHost, _e: *mut Exarg) {
    unsafe {
        if characters::reovim_spell_no_check(window(h), chars(h)) {
            return;
        }
        message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), h.messages);
        message::reovim_msg_start(h.messages);
        let mut i = 0;
        while i < (*languages(h)).len && !*nav(h).interrupted {
            let lp = entry(h, i);
            message::reovim_msg_puts(c"file: ".as_ptr().cast(), h.messages);
            message::reovim_msg_puts((*(*lp).lp_slang).sl_fname, h.messages);
            let p = (*(*lp).lp_slang).sl_info;
            if i < (*languages(h)).len || !p.is_null() {
                message::reovim_msg_putchar(10, h.messages);
            }
            if !p.is_null() {
                message::reovim_msg_puts(p, h.messages);
                if i < (*languages(h)).len - 1 {
                    message::reovim_msg_putchar(10, h.messages);
                }
            }
            i += 1;
        }
        message::reovim_msg_end(h.messages);
    }
}
unsafe fn ex_dump(h: &OutputHost, e: *mut Exarg) {
    unsafe {
        if characters::reovim_spell_no_check(window(h), chars(h)) {
            return;
        }
        let opts = chars(h).options;
        let language = options::reovim_get_option_value(h.option_ids[0], 2, opts);
        services::reovim_do_cmdline_cmd(c"new".as_ptr().cast(), h.commands);
        options::reovim_set_option_value_give_err(
            h.option_ids[1],
            OptionValue {
                kind: 0,
                data: OptionData { boolean: 1 },
            },
            2,
            opts,
        );
        options::reovim_set_option_value_give_err(h.option_ids[0], language, 2, opts);
        options::reovim_optval_free(language, opts);
        if !buffer::reovim_buffer_empty(buffer(h), h.buffers) {
            return;
        }
        dump(
            h,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            if (*e).forceit != 0 { COUNT } else { 0 },
        );
        if line_count(h) > 1 {
            memline::reovim_ml_delete_current(line_count(h), 0, nav(h).lines);
        }
        screen::reovim_redraw_later(
            window(h),
            h.invalid_redraw,
            (*(*nav(h).decorations).decoration).screen,
        );
    }
}
unsafe fn replace(h: &OutputHost, _e: *mut Exarg) {
    unsafe {
        let saved = *cursor(h);
        let wrap = *nav(h).wrapscan != 0;
        let mut previous = 0;
        let d = dict(h);
        let from = *d.replacement[1];
        let to = *d.replacement[0];
        if from.is_null() || to.is_null() {
            crate::message::emsg(c"E752: No previous spell replacement".as_ptr().cast());
            return;
        }
        let fromlen = text::length(from);
        let tolen = text::length(to);
        let difference = tolen as i64 - fromlen as i64;
        let pattern = allocation::reovim_xmalloc(fromlen + 7, d.allocation).cast::<u8>();
        language::join(
            pattern,
            fromlen + 7,
            &[c"\\V\\<".as_ptr().cast(), from, c"\\>".as_ptr().cast()],
        );
        let length = text::length(pattern);
        *nav(h).wrapscan.cast_mut() = 0;
        *(*h.printing).substitutions = 0;
        *(*h.printing).sub_lines = 0;
        (*cursor(h)).line = 0;
        loop {
            if *nav(h).interrupted
                || patterns::reovim_do_search(
                    ptr::null_mut(),
                    47,
                    47,
                    pattern,
                    length,
                    1,
                    0x400,
                    ptr::null_mut(),
                    h.search,
                ) == 0
                || undo::reovim_undo_save_cursor(h.undo) == 0
            {
                break;
            }
            let old = memline::reovim_ml_get_buf(buffer(h), (*cursor(h)).line, nav(h).lines);
            if difference <= 0
                || strncmp(
                    old.add((*cursor(h)).col as usize).cast(),
                    (*d.replacement[0]).cast(),
                    tolen,
                ) != 0
            {
                let size = (i64::from(memline::reovim_ml_get_length(
                    buffer(h),
                    (*cursor(h)).line,
                    nav(h).lines,
                )) + difference) as usize;
                let new = allocation::reovim_xmalloc(size + 1, d.allocation).cast::<u8>();
                let col = (*cursor(h)).col as usize;
                ptr::copy_nonoverlapping(old, new, col);
                ptr::copy_nonoverlapping(*d.replacement[0], new.add(col), tolen + 1);
                let suffix = old.add((*cursor(h)).col as usize + fromlen);
                ptr::copy_nonoverlapping(
                    suffix,
                    new.add(text::length(new)),
                    text::length(suffix) + 1,
                );
                memline::reovim_ml_replace_current((*cursor(h)).line, new, false, nav(h).lines);
                change::reovim_change_inserted(
                    (*cursor(h)).line,
                    (*cursor(h)).col,
                    fromlen as i32,
                    tolen as i32,
                    h.changes,
                );
                if (*cursor(h)).line != previous {
                    *(*h.printing).sub_lines += 1;
                    previous = (*cursor(h)).line;
                }
                *(*h.printing).substitutions += 1;
            }
            (*cursor(h)).col += tolen as i32;
        }
        *nav(h).wrapscan.cast_mut() = i32::from(wrap);
        *cursor(h) = saved;
        allocation::reovim_xfree(pattern.cast(), d.allocation);
        if *(*h.printing).substitutions == 0 {
            crate::message::semsg_fmt(
                c"E753: Not found: %s".as_ptr().cast(),
                &[crate::message::FormatArg::Str(*d.replacement[1])],
            );
        } else {
            printing::reovim_sub_message(false, h.printing);
        }
    }
}
macro_rules! export{($name:ident,$inner:ident,($($a:ident:$t:ty),*)->$r:ty)=>{
/// # Safety
/// Native records and callbacks follow the original dump,completion and edit ownership contracts.
#[unsafe(no_mangle)]pub unsafe extern "C-unwind" fn $name($($a:$t,)*host:*const OutputHost)->$r{unsafe{$inner(&*host,$($a),*)}}
};}
export!(reovim_spell_output_replace,replace,(e:*mut Exarg)->());
export!(reovim_spell_output_info,info,(e:*mut Exarg)->());
export!(reovim_spell_output_ex_dump,ex_dump,(e:*mut Exarg)->());
export!(reovim_spell_output_dump,dump,(p:*mut u8,i:i32,d:*mut i32,f:i32)->());
export!(reovim_spell_output_word,word,(s:*mut Slang,w:*mut u8,p:*mut u8,d:*mut i32,f:i32,b:i32,n:i32)->());
export!(reovim_spell_output_prefixes,prefixes,(s:*mut Slang,w:*mut u8,p:*mut u8,d:*mut i32,f:i32,b:i32,n:i32)->i32);
crate::foundations::layout!(
    reovim_spell_output_layout,
    OutputHost {
        navigation,
        commands,
        messages,
        completion,
        search,
        changes,
        undo,
        printing,
        buffers,
        option_ids,
        invalid_redraw,
        io,
        io_capacity
    }
);
