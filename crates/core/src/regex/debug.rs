//! Conditional NFA diagnostics share the live executor and Native log buffers.
use super::{NfaProg, Pim, RegexHost, State, Sub, Subs};
use crate::garray::{self, GArray};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
#[repr(C)]
pub struct DebugHost {
    pub regex: *const RegexHost,
    pub code: *mut u8,
    pub pim_buffer: *mut c_char,
    pub log: *mut *mut c_void,
    pub dump_path: *const c_char,
    pub run_path: *const c_char,
    pub stderr: unsafe extern "C" fn() -> *mut c_void,
    pub error: unsafe extern "C" fn(*const c_char),
}
unsafe extern "C" {
    fn fopen(path: *const u8, mode: *const u8) -> *mut c_void;
    fn fclose(file: *mut c_void) -> i32;
    fn fprintf(file: *mut c_void, format: *const u8, ...) -> i32;
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
}
macro_rules! export {
 ($symbol:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native host, executor, FILE and mutable diagnostic inputs obey their original lifetimes.
 #[unsafe(no_mangle)] pub unsafe extern "C" fn $symbol($($arg:$ty,)*host:*const DebugHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
 };
}
unsafe fn set_code(h: &DebugHost, mut character: i32) {
    unsafe {
        let newline = (FIRST_NL..=LAST_NL).contains(&character);
        if newline {
            character -= 31;
        }
        let text: &[u8] = match character {
            -1023 => b"NFA_MATCH ",
            -1024 => b"NFA_SPLIT ",
            -1014 => b"NFA_CONCAT ",
            -1002 => b"NFA_NEWL ",
            -1001 => b"NFA_ZSTART",
            -1000 => b"NFA_ZEND",
            -976 => b"NFA_BACKREF1",
            -975 => b"NFA_BACKREF2",
            -974 => b"NFA_BACKREF3",
            -973 => b"NFA_BACKREF4",
            -972 => b"NFA_BACKREF5",
            -971 => b"NFA_BACKREF6",
            -970 => b"NFA_BACKREF7",
            -969 => b"NFA_BACKREF8",
            -968 => b"NFA_BACKREF9",
            -967 => b"NFA_ZREF1",
            -966 => b"NFA_ZREF2",
            -965 => b"NFA_ZREF3",
            -964 => b"NFA_ZREF4",
            -963 => b"NFA_ZREF5",
            -962 => b"NFA_ZREF6",
            -961 => b"NFA_ZREF7",
            -960 => b"NFA_ZREF8",
            -959 => b"NFA_ZREF9",
            -958 => b"NFA_SKIP",
            -981 => b"NFA_PREV_ATOM_NO_WIDTH",
            -980 => b"NFA_PREV_ATOM_NO_WIDTH_NEG",
            -979 => b"NFA_PREV_ATOM_JUST_BEFORE",
            -978 => b"NFA_PREV_ATOM_JUST_BEFORE_NEG",
            -977 => b"NFA_PREV_ATOM_LIKE_PATTERN",
            -999 => b"NFA_NOPEN",
            -998 => b"NFA_NCLOSE",
            -997 => b"NFA_START_INVISIBLE",
            -996 => b"NFA_START_INVISIBLE_FIRST",
            -995 => b"NFA_START_INVISIBLE_NEG",
            -994 => b"NFA_START_INVISIBLE_NEG_FIRST",
            -993 => b"NFA_START_INVISIBLE_BEFORE",
            -992 => b"NFA_START_INVISIBLE_BEFORE_FIRST",
            -991 => b"NFA_START_INVISIBLE_BEFORE_NEG",
            -990 => b"NFA_START_INVISIBLE_BEFORE_NEG_FIRST",
            -989 => b"NFA_START_PATTERN",
            -988 => b"NFA_END_INVISIBLE",
            -987 => b"NFA_END_INVISIBLE_NEG",
            -986 => b"NFA_END_PATTERN",
            -985 => b"NFA_COMPOSING",
            -984 => b"NFA_END_COMPOSING",
            -982 => b"NFA_OPT_CHARS",
            -1007 => b"NFA_EOL ",
            -1008 => b"NFA_BOL ",
            -1005 => b"NFA_EOW ",
            -1006 => b"NFA_BOW ",
            -1003 => b"NFA_EOF ",
            -1004 => b"NFA_BOF ",
            -854 => b"NFA_LNUM ",
            -853 => b"NFA_LNUM_GT ",
            -852 => b"NFA_LNUM_LT ",
            -851 => b"NFA_COL ",
            -850 => b"NFA_COL_GT ",
            -849 => b"NFA_COL_LT ",
            -848 => b"NFA_VCOL ",
            -847 => b"NFA_VCOL_GT ",
            -846 => b"NFA_VCOL_LT ",
            -845 => b"NFA_MARK ",
            -844 => b"NFA_MARK_GT ",
            -843 => b"NFA_MARK_LT ",
            -855 => b"NFA_CURSOR ",
            -842 => b"NFA_VISUAL ",
            -983 => b"NFA_ANY_COMPOSING ",
            -1012 => b"NFA_STAR ",
            -1011 => b"NFA_STAR_NONGREEDY ",
            -1010 => b"NFA_QUEST",
            -1009 => b"NFA_QUEST_NON_GREEDY",
            -1022 => b"NFA_EMPTY",
            -1013 => b"NFA_OR",
            -1021 => b"NFA_START_COLL",
            -1020 => b"NFA_END_COLL",
            -1019 => b"NFA_START_NEG_COLL",
            -1018 => b"NFA_END_NEG_COLL",
            -1017 => b"NFA_RANGE",
            -1016 => b"NFA_RANGE_MIN",
            -1015 => b"NFA_RANGE_MAX",
            -841 => b"NFA_CLASS_ALNUM",
            -840 => b"NFA_CLASS_ALPHA",
            -839 => b"NFA_CLASS_BLANK",
            -838 => b"NFA_CLASS_CNTRL",
            -837 => b"NFA_CLASS_DIGIT",
            -836 => b"NFA_CLASS_GRAPH",
            -835 => b"NFA_CLASS_LOWER",
            -834 => b"NFA_CLASS_PRINT",
            -833 => b"NFA_CLASS_PUNCT",
            -832 => b"NFA_CLASS_SPACE",
            -831 => b"NFA_CLASS_UPPER",
            -830 => b"NFA_CLASS_XDIGIT",
            -829 => b"NFA_CLASS_TAB",
            -828 => b"NFA_CLASS_RETURN",
            -827 => b"NFA_CLASS_BACKSPACE",
            -826 => b"NFA_CLASS_ESCAPE",
            -825 => b"NFA_CLASS_IDENT",
            -824 => b"NFA_CLASS_KEYWORD",
            -823 => b"NFA_CLASS_FNAME",
            -917 => b"NFA_ANY",
            -916 => b"NFA_IDENT",
            -915 => b"NFA_SIDENT",
            -914 => b"NFA_KWORD",
            -913 => b"NFA_SKWORD",
            -912 => b"NFA_FNAME",
            -911 => b"NFA_SFNAME",
            -910 => b"NFA_PRINT",
            -909 => b"NFA_SPRINT",
            -908 => b"NFA_WHITE",
            -907 => b"NFA_NWHITE",
            -906 => b"NFA_DIGIT",
            -905 => b"NFA_NDIGIT",
            -904 => b"NFA_HEX",
            -903 => b"NFA_NHEX",
            -902 => b"NFA_OCTAL",
            -901 => b"NFA_NOCTAL",
            -900 => b"NFA_WORD",
            -899 => b"NFA_NWORD",
            -898 => b"NFA_HEAD",
            -897 => b"NFA_NHEAD",
            -896 => b"NFA_ALPHA",
            -895 => b"NFA_NALPHA",
            -894 => b"NFA_LOWER",
            -893 => b"NFA_NLOWER",
            -892 => b"NFA_UPPER",
            -891 => b"NFA_NUPPER",
            -890 => b"NFA_LOWER_IC",
            -889 => b"NFA_NLOWER_IC",
            -888 => b"NFA_UPPER_IC",
            -887 => b"NFA_NUPPER_IC",
            -957..=-948 => b"NFA_MOPEN(x)",
            -947..=-938 => b"NFA_MCLOSE(x)",
            -937..=-928 => b"NFA_ZOPEN(x)",
            -927..=-918 => b"NFA_ZCLOSE(x)",
            _ => b"CHAR(x)",
        };
        ptr::copy_nonoverlapping(text.as_ptr(), h.code, text.len());
        *h.code.add(text.len()) = 0;
        match character {
            -957..=-948 => *h.code.add(10) = (character - -957) as u8 + b'0',
            -947..=-938 => *h.code.add(11) = (character - -947) as u8 + b'0',
            -937..=-928 => *h.code.add(10) = (character - -937) as u8 + b'0',
            -927..=-918 => *h.code.add(11) = (character - -927) as u8 + b'0',
            _ => {}
        }
        if text == b"CHAR(x)" {
            *h.code.add(5) = character as u8;
        }
        if newline {
            // A default character can itself truncate the C string; strcat uses its actual length.
            let length = core::ffi::CStr::from_ptr(h.code.cast()).to_bytes().len();
            ptr::copy_nonoverlapping(c" + NEWLINE ".as_ptr().cast::<u8>(), h.code.add(length), 12);
        }
    }
}
const FIRST_NL: i32 = -886;
const LAST_NL: i32 = -856;
unsafe fn log_subexpr(h: &DebugHost, sub: *mut Sub) {
    unsafe {
        let r = &*h.regex;
        for group in 0..(*sub).used {
            if (*r.rex).single.is_null() {
                let p = (*sub).positions.multi[group as usize];
                fprintf(
                    *h.log,
                    c"*** group %d, start: c=%d, l=%d, end: c=%d, l=%d\n"
                        .as_ptr()
                        .cast(),
                    group,
                    p.start_col,
                    p.start_line,
                    p.end_col,
                    p.end_line,
                );
            } else {
                let p = (*sub).positions.single[group as usize];
                let start: *const u8 = if p.start.is_null() {
                    c"NULL".as_ptr().cast()
                } else {
                    p.start.cast()
                };
                let end: *const u8 = if p.end.is_null() {
                    c"NULL".as_ptr().cast()
                } else {
                    p.end.cast()
                };
                fprintf(
                    *h.log,
                    c"*** group %d, start: \"%s\", end: \"%s\"\n"
                        .as_ptr()
                        .cast(),
                    group,
                    start,
                    end,
                );
            }
        }
    }
}
unsafe fn log_subsexpr(h: &DebugHost, subs: *mut Subs) {
    unsafe {
        log_subexpr(h, &raw mut (*subs).normal);
        if (*(*h.regex).rex).zgroups != 0 {
            log_subexpr(h, &raw mut (*subs).syntax);
        }
    }
}
unsafe fn pim_info(h: &DebugHost, pim: *const Pim) -> *mut c_char {
    unsafe {
        if pim.is_null() || (*pim).result == 0 {
            *h.pim_buffer = 0;
        } else {
            let rex = (*h.regex).rex;
            let col = if (*rex).single.is_null() {
                (*pim).end.pos.col
            } else {
                (*pim).end.ptr.offset_from((*rex).input) as i32
            };
            snprintf(h.pim_buffer.cast(), 30, c" PIM col %d".as_ptr().cast(), col);
        }
        h.pim_buffer
    }
}
unsafe fn open_debug_log(h: &DebugHost, result: i32) {
    unsafe {
        *h.log = fopen(h.run_path.cast(), c"a".as_ptr().cast());
        if (*h.log).is_null() {
            (h.error)(
                c"Could not open temporary log file for writing, displaying on stderr... "
                    .as_ptr()
                    .cast(),
            );
            *h.log = (h.stderr)();
        }
        fprintf(*h.log, c"****************************\n".as_ptr().cast());
        fprintf(
            *h.log,
            c"FINISHED RUNNING nfa_regmatch() recursively\n"
                .as_ptr()
                .cast(),
        );
        let result = if result == 1 {
            c"OK"
        } else if result == -1 {
            c"MAYBE"
        } else {
            c"FALSE"
        };
        fprintf(*h.log, c"MATCH = %s\n".as_ptr().cast(), result.as_ptr());
        fprintf(*h.log, c"****************************\n".as_ptr().cast());
    }
}
unsafe fn report_state(
    h: &DebugHost,
    action: *const c_char,
    sub: *mut Sub,
    state: *mut State,
    lid: i32,
    pim: *mut Pim,
) {
    unsafe {
        let rex = (*h.regex).rex;
        let col = if (*sub).used <= 0 {
            -1
        } else if (*rex).single.is_null() {
            (*sub).positions.multi[0].start_col
        } else {
            (*sub).positions.single[0].start.offset_from((*rex).line) as i32
        };
        set_code(h, (*state).c);
        if (*h.log).is_null() {
            open_debug_log(h, -1);
        }
        let pim = pim_info(h, pim);
        fprintf(
            *h.log,
            c"> %s state %d to list %d. char %d: %s (start col %d)%s\n"
                .as_ptr()
                .cast(),
            action,
            (*state).id.abs(),
            lid,
            (*state).c,
            h.code,
            col,
            pim,
        );
    }
}
unsafe fn print_state2(h: &DebugHost, file: *mut c_void, state: *mut State, indent: *mut GArray) {
    unsafe {
        if state.is_null() {
            return;
        }
        fprintf(file, c"(%2d)".as_ptr().cast(), (*state).id.abs());
        let p = (*indent).data;
        if (*indent).len >= 3 {
            let last = (*indent).len as usize - 3;
            // Native strncpy pads a zero byte; preserve that behavior before restoring the two bytes.
            let first = *p.add(last);
            let second = if first == 0 { 0 } else { *p.add(last + 1) };
            *p.add(last) = b'+';
            *p.add(last + 1) = b'-';
            fprintf(file, c" %s".as_ptr().cast(), p);
            *p.add(last) = first;
            *p.add(last + 1) = second;
        } else {
            fprintf(file, c" %s".as_ptr().cast(), p);
        }
        set_code(h, (*state).c);
        fprintf(
            file,
            c"%s (%d) (id=%d) val=%d\n".as_ptr().cast(),
            h.code,
            (*state).c,
            (*state).id.abs(),
            (*state).val,
        );
        if (*state).id < 0 {
            return;
        }
        (*state).id = -(*state).id.abs();
        let arrays = (*(*h.regex).values).array;
        (*indent).len -= 1;
        let branch = if (*state).out1.is_null() {
            b"  "
        } else {
            b"| "
        };
        garray::concat(arrays, indent, branch.as_ptr(), 2);
        garray::reovim_ga_append(arrays, indent, 0);
        print_state2(h, file, (*state).out, indent);
        (*indent).len -= 3;
        garray::concat(arrays, indent, b"  ".as_ptr(), 2);
        garray::reovim_ga_append(arrays, indent, 0);
        print_state2(h, file, (*state).out1, indent);
        (*indent).len -= 3;
        garray::reovim_ga_append(arrays, indent, 0);
    }
}
unsafe fn print_state(h: &DebugHost, file: *mut c_void, state: *mut State) {
    unsafe {
        let arrays = (*(*h.regex).values).array;
        let mut indent = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 64,
            data: ptr::null_mut(),
        };
        garray::reovim_ga_append(arrays, &mut indent, 0);
        print_state2(h, file, state, &mut indent);
        garray::clear(arrays, &mut indent);
    }
}
unsafe fn dump(h: &DebugHost, prog: *mut NfaProg) {
    unsafe {
        let file = fopen(h.dump_path.cast(), c"a".as_ptr().cast());
        if file.is_null() {
            return;
        }
        print_state(h, file, (*prog).start);
        if (*prog).anchored != 0 {
            fprintf(file, c"reganch: %d\n".as_ptr().cast(), (*prog).anchored);
        }
        if (*prog).first != 0 {
            fprintf(
                file,
                c"regstart: %c (decimal: %d)\n".as_ptr().cast(),
                (*prog).first,
                (*prog).first,
            );
        }
        if !(*prog).text.is_null() {
            fprintf(file, c"match_text: \"%s\"\n".as_ptr().cast(), (*prog).text);
        }
        fclose(file);
    }
}
unsafe fn postfix_dump(h: &DebugHost, expr: *mut u8, result: i32) {
    unsafe {
        let file = fopen(h.dump_path.cast(), c"a".as_ptr().cast());
        if file.is_null() {
            return;
        }
        fprintf(file, c"\n-------------------------\n".as_ptr().cast());
        if result == 0 {
            fprintf(file, c">>> NFA engine failed... \n".as_ptr().cast());
        } else if result == 1 {
            fprintf(file, c">>> NFA engine succeeded !\n".as_ptr().cast());
        }
        fprintf(
            file,
            c"Regexp: \"%s\"\nPostfix notation (char): \""
                .as_ptr()
                .cast(),
            expr,
        );
        let r = &*h.regex;
        let mut p = *r.post_start;
        // Match Native left-to-right read-before-bound check,including its trailing zero allocation.
        while *p != 0 && p < *r.post_ptr {
            set_code(h, *p);
            fprintf(file, c"%s, ".as_ptr().cast(), h.code);
            p = p.add(1);
        }
        fprintf(file, c"\"\nPostfix notation (int): ".as_ptr().cast());
        p = *r.post_start;
        while *p != 0 && p < *r.post_ptr {
            fprintf(file, c"%d ".as_ptr().cast(), *p);
            p = p.add(1);
        }
        fprintf(file, c"\n\n".as_ptr().cast());
        fclose(file);
    }
}
export!(reovim_regex_debug_code,set_code,(character:i32)->());
export!(reovim_regex_debug_subexpr,log_subexpr,(sub:*mut Sub)->());
export!(reovim_regex_debug_subsexpr,log_subsexpr,(subs:*mut Subs)->());
export!(reovim_regex_debug_pim,pim_info,(pim:*const Pim)->*mut c_char);
export!(reovim_regex_debug_open,open_debug_log,(result:i32)->());
export!(reovim_regex_debug_report,report_state,(action:*const c_char,sub:*mut Sub,state:*mut State,lid:i32,pim:*mut Pim)->());
export!(reovim_regex_debug_print2,print_state2,(file:*mut c_void,state:*mut State,indent:*mut GArray)->());
export!(reovim_regex_debug_print,print_state,(file:*mut c_void,state:*mut State)->());
export!(reovim_regex_debug_dump,dump,(prog:*mut NfaProg)->());
export!(reovim_regex_debug_postfix,postfix_dump,(expr:*mut u8,result:i32)->());
crate::foundations::layout!(
    reovim_regex_debug_layout,
    DebugHost {
        regex,
        code,
        pim_buffer,
        log,
        dump_path,
        run_path,
        stderr,
        error
    }
);

#[repr(C)]
pub struct BtHost {
    pub regex: *const RegexHost,
    pub buffer: *mut u8,
    pub log_path: *const u8,
    pub stdout: unsafe extern "C" fn() -> *mut c_void,
    pub transchar: unsafe extern "C" fn(i32) -> *mut u8,
    pub compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
}
unsafe fn property(h: &BtHost, op: *const u8) -> *mut u8 {
    unsafe {
        let opcode = *op as i32;
        *h.buffer = b':';
        *h.buffer.add(1) = 0;
        let text: &[u8] = match opcode {
            1 => b"BOL",
            2 => b"EOL",
            201 => b"BOF",
            202 => b"EOF",
            203 => b"CURSOR",
            208 => b"RE_VISUAL",
            204 => b"RE_LNUM",
            207 => b"RE_MARK",
            205 => b"RE_COL",
            206 => b"RE_VCOL",
            15 => b"BOW",
            16 => b"EOW",
            20 => b"ANY",
            50 => b"ANY+NL",
            21 => b"ANYOF",
            51 => b"ANYOF+NL",
            22 => b"ANYBUT",
            52 => b"ANYBUT+NL",
            23 => b"IDENT",
            53 => b"IDENT+NL",
            24 => b"SIDENT",
            54 => b"SIDENT+NL",
            25 => b"KWORD",
            55 => b"KWORD+NL",
            26 => b"SKWORD",
            56 => b"SKWORD+NL",
            27 => b"FNAME",
            57 => b"FNAME+NL",
            28 => b"SFNAME",
            58 => b"SFNAME+NL",
            29 => b"PRINT",
            59 => b"PRINT+NL",
            30 => b"SPRINT",
            60 => b"SPRINT+NL",
            31 => b"WHITE",
            61 => b"WHITE+NL",
            32 => b"NWHITE",
            62 => b"NWHITE+NL",
            33 => b"DIGIT",
            63 => b"DIGIT+NL",
            34 => b"NDIGIT",
            64 => b"NDIGIT+NL",
            35 => b"HEX",
            65 => b"HEX+NL",
            36 => b"NHEX",
            66 => b"NHEX+NL",
            37 => b"OCTAL",
            67 => b"OCTAL+NL",
            38 => b"NOCTAL",
            68 => b"NOCTAL+NL",
            39 => b"WORD",
            69 => b"WORD+NL",
            40 => b"NWORD",
            70 => b"NWORD+NL",
            41 => b"HEAD",
            71 => b"HEAD+NL",
            42 => b"NHEAD",
            72 => b"NHEAD+NL",
            43 => b"ALPHA",
            73 => b"ALPHA+NL",
            44 => b"NALPHA",
            74 => b"NALPHA+NL",
            45 => b"LOWER",
            75 => b"LOWER+NL",
            46 => b"NLOWER",
            76 => b"NLOWER+NL",
            47 => b"UPPER",
            77 => b"UPPER+NL",
            48 => b"NUPPER",
            78 => b"NUPPER+NL",
            3 => b"BRANCH",
            5 => b"EXACTLY",
            6 => b"NOTHING",
            4 => b"BACK",
            0 => b"END",
            80 => b"MATCH START",
            90 => b"MATCH END",
            150 => b"NOPEN",
            151 => b"NCLOSE",
            7 => b"STAR",
            8 => b"PLUS",
            10 => b"NOMATCH",
            9 => b"MATCH",
            11 => b"BEHIND",
            12 => b"NOBEHIND",
            13 => b"SUBPAT",
            17 => b"BRACE_LIMITS",
            14 => b"BRACE_SIMPLE",
            200 => b"MULTIBYTECODE",
            18 => b"NEWL",
            _ => b"",
        };
        if !text.is_empty() {
            ptr::copy_nonoverlapping(text.as_ptr(), h.buffer.add(1), text.len());
            *h.buffer.add(text.len() + 1) = 0;
        } else {
            let (format, number) = match opcode {
                81..=89 => (c"MOPEN%d", opcode - 80),
                91..=99 => (c"MCLOSE%d", opcode - 90),
                101..=109 => (c"BACKREF%d", opcode - 100),
                111..=119 => (c"ZOPEN%d", opcode - 110),
                121..=129 => (c"ZCLOSE%d", opcode - 120),
                131..=139 => (c"ZREF%d", opcode - 130),
                140..=149 => (c"BRACE_COMPLEX%d", opcode - 140),
                _ => (c"corrupt %d", opcode),
            };
            snprintf(h.buffer.add(1), 49, format.as_ptr().cast(), number);
        }
        h.buffer
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn bt_dump(
    h: &BtHost,
    pattern: *mut u8,
    program: *mut u8,
    size: i32,
    start: i32,
    anchored: u8,
    must: *mut u8,
) {
    unsafe {
        let file = if h.log_path.is_null() {
            (h.stdout)()
        } else {
            fopen(h.log_path, c"a".as_ptr().cast())
        };
        if file.is_null() {
            return;
        }
        fprintf(
            file,
            c"-------------------------------------\n\r\nregcomp(%s):\r\n"
                .as_ptr()
                .cast(),
            pattern,
        );
        let mut scan = program.add(1);
        let mut op = 5;
        let mut end = ptr::null_mut::<u8>();
        let limit = program.offset(size as isize);
        while (op != 0 || scan <= end) && scan < limit {
            op = *scan as i32;
            let name = property(h, scan);
            fprintf(
                file,
                c"%2d%s".as_ptr().cast(),
                scan.offset_from(program) as i32,
                name,
            );
            let next = if scan.add(3) <= limit {
                super::regnext(&*h.regex, scan)
            } else {
                ptr::null_mut()
            };
            if next.is_null() {
                fprintf(file, c"(0)".as_ptr().cast());
            } else {
                fprintf(
                    file,
                    c"(%d)".as_ptr().cast(),
                    next.offset_from(program) as i32,
                );
            }
            if end < next {
                end = next;
            }
            let operand = |p: *const u8| -> i64 {
                u32::from_be_bytes([*p.add(3), *p.add(4), *p.add(5), *p.add(6)]) as i64
            };
            if op == 17 {
                fprintf(
                    file,
                    c" minval %lld, maxval %lld".as_ptr().cast(),
                    operand(scan),
                    operand(scan.add(4)),
                );
                scan = scan.add(8);
            } else if op == 11 || op == 12 {
                fprintf(file, c" count %lld".as_ptr().cast(), operand(scan));
                scan = scan.add(4);
            } else if (204..=206).contains(&op) {
                fprintf(file, c" count %lld".as_ptr().cast(), operand(scan));
                scan = scan.add(5);
            }
            scan = scan.add(3);
            if op == 200 {
                fprintf(
                    file,
                    c" mbc=%d".as_ptr().cast(),
                    crate::utf8::reovim_utf_ptr2char(scan),
                );
                scan = scan.add(crate::grapheme::reovim_utfc_ptr2len(scan, h.compose) as usize);
            }
            if matches!(op, 21 | 51 | 22 | 52 | 5) {
                fprintf(file, c"\nxxxxxxxxx\n".as_ptr().cast());
                while *scan != 0 && scan < limit {
                    fprintf(file, c"%c".as_ptr().cast(), *scan as i32);
                    scan = scan.add(crate::grapheme::reovim_utfc_ptr2len(scan, h.compose) as usize);
                }
                fprintf(file, c"\nxxxxxxxxx\n".as_ptr().cast());
                scan = scan.add(1);
            }
            fprintf(file, c"\r\n".as_ptr().cast());
        }
        if start != 0 {
            let text = if start < 256 {
                (h.transchar)(start)
            } else {
                c"multibyte".as_ptr().cast_mut().cast()
            };
            fprintf(
                file,
                c"start `%s' 0x%x; ".as_ptr().cast(),
                text,
                start as u32,
            );
        }
        if anchored != 0 {
            fprintf(file, c"anchored; ".as_ptr().cast());
        }
        if !must.is_null() {
            fprintf(file, c"must have \"%s\"".as_ptr().cast(), must);
        }
        fprintf(file, c"\r\n".as_ptr().cast());
        if !h.log_path.is_null() {
            fclose(file);
        }
    }
}
/// # Safety
/// Native supplies the actual conditional program fields and live stream/name buffer owners.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_regex_debug_bt_dump(
    pattern: *mut u8,
    program: *mut u8,
    size: i32,
    start: i32,
    anchored: u8,
    must: *mut u8,
    host: *const BtHost,
) {
    unsafe { bt_dump(&*host, pattern, program, size, start, anchored, must) }
}
/// # Safety
/// op is readable and host owns the Native static diagnostic buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_regex_debug_property(
    op: *const u8,
    host: *const BtHost,
) -> *mut u8 {
    unsafe { property(&*host, op) }
}
#[repr(C)]
pub struct ErrorHost {
    pub regex: *const RegexHost,
    pub debug: *const DebugHost,
    pub path: *const u8,
    pub expr: *const *mut u8,
}
/// # Safety
/// Optional diagnostic path/host and postfix bounds follow Native's original stack-error contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_regex_stack_error(
    postfix: *mut i32,
    end: *mut i32,
    current: *mut i32,
    host: *const ErrorHost,
) {
    unsafe {
        let h = &*host;
        if !h.path.is_null() {
            let file = fopen(h.path, c"a".as_ptr().cast());
            if !file.is_null() {
                fprintf(file, c"Error popping the stack!\n".as_ptr().cast());
                if !h.debug.is_null() {
                    fprintf(file, c"Current regexp is \"%s\"\n".as_ptr().cast(), *h.expr);
                }
                fprintf(file, c"Postfix form is: ".as_ptr().cast());
                let output = |p: *mut i32| {
                    if h.debug.is_null() {
                        fprintf(file, c"%d, ".as_ptr().cast(), *p);
                    } else {
                        let d = &*h.debug;
                        set_code(d, *p);
                        fprintf(file, c"%s, ".as_ptr().cast(), d.code);
                    }
                };
                let mut p = postfix;
                while p < end {
                    output(p);
                    p = p.add(1);
                }
                if !h.debug.is_null() {
                    set_code(&*h.debug, *current);
                }
                fprintf(file, c"\nCurrent position is: ".as_ptr().cast());
                p = postfix;
                while p <= current {
                    output(p);
                    p = p.add(1);
                }
                fprintf(file, c"\n--------------------------\n".as_ptr().cast());
                fclose(file);
            }
        }
        // Native st_error emits the message without changing rc_did_emsg.
        ((*h.regex).message)(c"E874: (NFA) Could not pop the stack!".as_ptr().cast());
    }
}
crate::foundations::layout!(
    reovim_regex_bt_debug_layout,
    BtHost {
        regex,
        buffer,
        log_path,
        stdout,
        transchar,
        compose
    }
);
crate::foundations::layout!(
    reovim_regex_error_layout,
    ErrorHost {
        regex,
        debug,
        path,
        expr
    }
);
