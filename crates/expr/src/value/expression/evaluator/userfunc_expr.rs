//! Pre-parsed expressions for `userfunc_vm` (RS-044 stage 2).
//!
//! When every `:let`/`:call`/`:return`/`:if`/`:while` expression of a function
//! parses into [`Expr`], its `l:` variables live in stack slots and each operator
//! runs through the primitive `eval1` would use (`typval_compare`,
//! `eval_addsub_number`, `eexe_mod_op`, ...). Anything outside the subset makes
//! the parser return `None`, and the function keeps the stage-1 source-text path.

use super::*;
use crate::value::expression::evaluator::retired::hosts;
use crate::value::typval_retired::{entry_tv_clear, entry_tv_copy};
use core::cell::Cell;
use core::ffi::c_void;
use reovim_features::safe_facade::TypvalMut;

pub(super) const MAX_LOCALS: usize = 16;
const MAX_CALL_ARGS: usize = 8;

/// Builtins a slot-local call may use: they neither evaluate strings, look variables
/// up by name, nor run script code, so slot locals need not be visible to them. Any
/// other builtin keeps the function on the `l:` dict path.
const PURE_BUILTINS: &[&[u8]] = &[
    b"abs",
    b"add",
    b"and",
    b"byte2line",
    b"byteidx",
    b"byteidxcomp",
    b"ceil",
    b"char2nr",
    b"charcol",
    b"charidx",
    b"col",
    b"copy",
    b"count",
    b"cursor",
    b"deepcopy",
    b"empty",
    b"escape",
    b"extend",
    b"float2nr",
    b"floor",
    b"fnameescape",
    b"garbagecollect",
    b"get",
    b"getcurpos",
    b"getline",
    b"getpos",
    b"has",
    b"has_key",
    b"indent",
    b"index",
    b"insert",
    b"invert",
    b"items",
    b"join",
    b"keys",
    b"len",
    b"line",
    b"line2byte",
    b"list2str",
    b"match",
    b"matchend",
    b"matchlist",
    b"matchstr",
    b"matchstrpos",
    b"max",
    b"min",
    b"nextnonblank",
    b"nr2char",
    b"or",
    b"prevnonblank",
    b"range",
    b"remove",
    b"repeat",
    b"reverse",
    b"shiftwidth",
    b"slice",
    b"split",
    b"str2float",
    b"str2nr",
    b"strcharpart",
    b"strchars",
    b"strdisplaywidth",
    b"stridx",
    b"string",
    b"strlen",
    b"strpart",
    b"strridx",
    b"strtrans",
    b"strwidth",
    b"synID",
    b"synIDattr",
    b"synIDtrans",
    b"test_garbagecollect_now",
    b"tolower",
    b"toupper",
    b"tr",
    b"trim",
    b"type",
    b"values",
    b"virtcol",
    b"xor",
];

/// A regex program compiled on first use and owned by its `Expr::Regex` node.
pub(super) struct CachedRegex {
    program: Cell<*mut c_void>,
    key: Cell<(i32, u64)>,
    may_use_previous_sub: bool,
}

impl CachedRegex {
    fn new(pattern: &[u8]) -> Self {
        Self {
            program: Cell::new(ptr::null_mut()),
            key: Cell::new((0, 0)),
            may_use_previous_sub: pattern.contains(&b'~'),
        }
    }
}

impl Drop for CachedRegex {
    fn drop(&mut self) {
        let p = self.program.get();
        if !p.is_null() {
            // SAFETY: `p` came from `regex_compile` (or a regex_exec engine switch) and only
            // this node holds it.
            unsafe {
                crate::regex::boundaries::reovim_regex_free_program(p.cast());
            }
        }
    }
}

pub(super) enum Expr {
    /// NUL-terminated source text, evaluated by `eval1` (functions outside the subset).
    Raw(Box<[u8]>),
    Int(i64),
    /// NUL-terminated string literal.
    Str(Box<[u8]>),
    /// Slot and the NUL-terminated name as written (for E121).
    Local(u8, Box<[u8]>),
    Arg(u8),
    VimVar(i32),
    /// `-`, `+` or `!` applied by `eval7_leader`.
    Leader(u8, Box<Expr>),
    /// `&&` (`true`) or `||` (`false`).
    Logic(bool, Box<Expr>, Box<Expr>),
    /// `+`, `-`, `*`, `/`, `%`, or `.` for `..`.
    Arith(u8, Box<Expr>, Box<Expr>),
    /// `typval_compare` kind, then `#`, `?` or 0 (use `'ignorecase'`).
    Cmp(i32, u8, Box<Expr>, Box<Expr>),
    /// `&ignorecase` / `&ic`.
    OptIc,
    /// Builtin when `def` is non-null, else a user function; `name` is NUL-terminated.
    Call {
        def: *const Builtin,
        name: Box<[u8]>,
        args: Box<[Expr]>,
    },
    /// `subject =~ 'pat'`, `!~` (`kind` 7/8, case mode as in `Cmp`), or `match(subject,
    /// 'pat')` (`kind` 0, `def` is `match`), with the pattern NUL-terminated.
    Regex {
        kind: i32,
        ic: u8,
        def: *const Builtin,
        subject: Box<Expr>,
        pat: Box<[u8]>,
        prog: CachedRegex,
    },
}

pub(super) struct CompileEnv<'a> {
    /// Parameters without a default value, in order (`a:name` reads `args[i]`).
    pub(super) params: Vec<&'a [u8]>,
    locals: Vec<&'a [u8]>,
    builtin_calls: Vec<&'a [u8]>,
}

impl<'a> CompileEnv<'a> {
    pub(super) fn new(params: Vec<&'a [u8]>) -> Self {
        Self {
            params,
            locals: Vec::new(),
            builtin_calls: Vec::new(),
        }
    }

    fn local(&self, name: &[u8]) -> Option<u8> {
        self.locals.iter().position(|&n| n == name).map(|i| i as u8)
    }

    /// Slot for a `:let` target. Uppercase names may hold a Funcref that a call
    /// would resolve, `version` is `v:version` in every scope, and `self`,
    /// `firstline` and `lastline` are read-only `l:` entries of dict/range functions.
    fn intern(&mut self, name: &'a [u8]) -> Option<u8> {
        if name[0].is_ascii_uppercase()
            || matches!(name, b"version" | b"self" | b"firstline" | b"lastline")
        {
            return None;
        }
        if let Some(slot) = self.local(name) {
            return Some(slot);
        }
        (self.locals.len() < MAX_LOCALS).then(|| {
            self.locals.push(name);
            (self.locals.len() - 1) as u8
        })
    }

    /// `false` when a local shares a called builtin's name: a Funcref held there
    /// would be called instead of the builtin.
    pub(super) fn consistent(&self) -> bool {
        !self.locals.iter().any(|l| self.builtin_calls.contains(l))
    }
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn ident_len(s: &[u8]) -> usize {
    if s.first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        s.iter().take_while(|&&b| is_ident(b)).count()
    } else {
        0
    }
}

struct Parser<'a, 'b> {
    src: &'a [u8],
    pos: usize,
    env: &'b mut CompileEnv<'a>,
}

impl<'a> Parser<'a, '_> {
    fn skip_ws(&mut self) {
        while matches!(self.src.get(self.pos), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn eat(&mut self, pat: &[u8]) -> bool {
        self.skip_ws();
        let hit = self.src[self.pos..].starts_with(pat);
        if hit {
            self.pos += pat.len();
        }
        hit
    }

    fn logic(&mut self, and: bool) -> Option<Expr> {
        let next = |p: &mut Self| if and { p.compare() } else { p.logic(true) };
        let mut lhs = next(self)?;
        while self.eat(if and { b"&&" } else { b"||" }) {
            lhs = Expr::Logic(and, Box::new(lhs), Box::new(next(self)?));
        }
        Some(lhs)
    }

    fn compare(&mut self) -> Option<Expr> {
        let lhs = self.additive()?;
        const OPS: [(&[u8], i32); 8] = [
            (b"==", 1),
            (b"!=", 2),
            (b">=", 4),
            (b"<=", 6),
            (b"=~", 7),
            (b"!~", 8),
            (b">", 3),
            (b"<", 5),
        ];
        let Some(&(_, kind)) = OPS.iter().find(|(op, _)| self.eat(op)) else {
            return Some(lhs);
        };
        let ic = match self.peek() {
            Some(c @ (b'#' | b'?')) => {
                self.pos += 1;
                c
            }
            _ => 0,
        };
        let (subject, rhs) = (Box::new(lhs), self.additive()?);
        Some(match rhs {
            Expr::Str(pat) if kind >= 7 => Expr::Regex {
                kind,
                ic,
                def: ptr::null(),
                subject,
                prog: CachedRegex::new(&pat),
                pat,
            },
            rhs => Expr::Cmp(kind, ic, subject, Box::new(rhs)),
        })
    }

    fn additive(&mut self) -> Option<Expr> {
        let mut lhs = self.multiplicative()?;
        loop {
            self.skip_ws();
            let rest = &self.src[self.pos..];
            let (op, len) = match rest {
                [b'.', b'.', ..] => (b'.', 2),
                [b'+', next, ..] | [b'-', next, ..] if !matches!(next, b'=' | b'>') => (rest[0], 1),
                [b'+' | b'-'] => return None,
                _ => return Some(lhs),
            };
            self.pos += len;
            lhs = Expr::Arith(op, Box::new(lhs), Box::new(self.multiplicative()?));
        }
    }

    fn multiplicative(&mut self) -> Option<Expr> {
        let mut lhs = self.unary()?;
        loop {
            self.skip_ws();
            let Some(op @ (b'*' | b'/' | b'%')) = self.peek() else {
                return Some(lhs);
            };
            self.pos += 1;
            lhs = Expr::Arith(op, Box::new(lhs), Box::new(self.unary()?));
        }
    }

    fn unary(&mut self) -> Option<Expr> {
        self.skip_ws();
        match self.peek() {
            Some(op @ (b'-' | b'+' | b'!')) => {
                self.pos += 1;
                Some(match (op, self.unary()?) {
                    (b'-', Expr::Int(n)) => Expr::Int(-n),
                    (_, rhs) => Expr::Leader(op, Box::new(rhs)),
                })
            }
            _ => self.primary(),
        }
    }

    fn string(&mut self, quote: u8) -> Option<Expr> {
        let mut out = Vec::new();
        loop {
            let c = *self.src.get(self.pos)?;
            self.pos += 1;
            match c {
                b'\'' if quote == b'\'' && self.peek() == Some(b'\'') => {
                    self.pos += 1;
                    out.push(b'\'');
                }
                _ if c == quote => break,
                b'\\' if quote == b'"' => {
                    out.push(match *self.src.get(self.pos)? {
                        c @ (b'\\' | b'"') => c,
                        b'n' => b'\n',
                        b't' => b'\t',
                        b'r' => b'\r',
                        _ => return None,
                    });
                    self.pos += 1;
                }
                _ => out.push(c),
            }
        }
        out.push(0);
        Some(Expr::Str(out.into_boxed_slice()))
    }

    fn primary(&mut self) -> Option<Expr> {
        let rest = &self.src[self.pos..];
        let b = *rest.first()?;
        if b == b'(' {
            self.pos += 1;
            let inner = self.logic(false)?;
            return self.eat(b")").then_some(inner);
        }
        if b == b'\'' || b == b'"' {
            self.pos += 1;
            return self.string(b);
        }
        if b == b'&' {
            let len = rest[1..].iter().take_while(|&&c| is_ident(c)).count();
            self.pos += 1 + len;
            return matches!(&rest[1..1 + len], b"ignorecase" | b"ic").then_some(Expr::OptIc);
        }
        if b.is_ascii_digit() {
            let len = rest.iter().take_while(|c| c.is_ascii_digit()).count();
            // Octal (`017`), hex, binary, floats and blobs stay with `eval1`.
            if (b == b'0' && len > 1) || rest.get(len).is_some_and(|&c| is_ident(c) || c == b'.') {
                return None;
            }
            self.pos += len;
            return core::str::from_utf8(&rest[..len])
                .ok()?
                .parse()
                .ok()
                .map(Expr::Int);
        }
        let len = ident_len(rest);
        if len == 0 {
            return None;
        }
        self.pos += len;
        let ident = &rest[..len];
        if len == 1 && self.peek() == Some(b':') {
            let name_len = ident_len(&rest[2..]);
            let name = &rest[2..2 + name_len];
            self.pos += 1 + name_len;
            return match b {
                b'a' => self
                    .env
                    .params
                    .iter()
                    .position(|&p| p == name)
                    .map(|i| Expr::Arg(i as u8)),
                b'l' => self.local(name, &rest[..2 + name_len]),
                b'v' => match name {
                    b"count" => Some(Expr::VimVar(0)),
                    b"count1" => Some(Expr::VimVar(1)),
                    b"version" => Some(Expr::VimVar(8)),
                    b"lnum" => Some(Expr::VimVar(9)),
                    _ => None,
                },
                _ => None,
            };
        }
        if self.peek() != Some(b'(') {
            return self.local(ident, ident);
        }
        self.pos += 1;
        let mut args = Vec::new();
        if !self.eat(b")") {
            loop {
                if args.len() == MAX_CALL_ARGS {
                    return None;
                }
                args.push(self.logic(false)?);
                if self.eat(b")") {
                    break;
                }
                if !self.eat(b",") {
                    return None;
                }
            }
        }
        self.call(ident, args)
    }

    fn local(&self, name: &[u8], written: &[u8]) -> Option<Expr> {
        let slot = self.env.local(name)?;
        Some(Expr::Local(slot, nul_box(written)))
    }

    fn call(&mut self, ident: &'a [u8], mut args: Vec<Expr>) -> Option<Expr> {
        let name = nul_box(ident);
        if ident[0].is_ascii_uppercase() {
            let args = args.into_boxed_slice();
            return Some(Expr::Call {
                def: ptr::null(),
                name,
                args,
            });
        }
        if !PURE_BUILTINS.contains(&ident) {
            return None;
        }
        // SAFETY: `name` is NUL-terminated; `builtin_lookup` reads the static builtin table.
        let def = unsafe { vars::retired::builtin_lookup(name.as_ptr()) };
        if def.is_null() {
            return None;
        }
        // SAFETY: `def` points into the static builtin table.
        let (min, max) = unsafe { (usize::from((*def).min), usize::from((*def).max)) };
        if args.len() < min || args.len() > max {
            return None;
        }
        self.env.builtin_calls.push(ident);
        if let (b"match", [_, Expr::Str(_)]) = (ident, args.as_slice()) {
            let Some(Expr::Str(pat)) = args.pop() else {
                return None;
            };
            let subject = Box::new(args.pop()?);
            let prog = CachedRegex::new(&pat);
            return Some(Expr::Regex {
                kind: 0,
                ic: 0,
                def,
                subject,
                pat,
                prog,
            });
        }
        let args = args.into_boxed_slice();
        Some(Expr::Call { def, name, args })
    }
}

/// Parses a whole `:call`/`:return`/`:if` argument; a trailing `"` comment is allowed.
#[inline(never)]
pub(super) fn parse_expr<'a>(src: &'a [u8], env: &mut CompileEnv<'a>) -> Option<Expr> {
    let mut p = Parser { src, pos: 0, env };
    let expr = p.logic(false)?;
    p.skip_ws();
    matches!(p.peek(), None | Some(b'"')).then_some(expr)
}

pub(super) struct LetLocal {
    /// Slot, or `None` for an option (`&name`).
    pub(super) slot: Option<u8>,
    /// NUL-terminated target as written (for E121/E704, or `let_option`).
    pub(super) name: Box<[u8]>,
    /// `=`, or the operator of `+=`, `-=`, `*=`, `/=`, `%=`, `.=`/`..=`.
    pub(super) op: u8,
    pub(super) rhs: Expr,
}

/// Parses `name = expr`, `l:name op= expr` or `&name op= expr` for a `:let`.
#[inline(never)]
pub(super) fn parse_let<'a>(rest: &'a [u8], env: &mut CompileEnv<'a>) -> Option<LetLocal> {
    let option = rest.starts_with(b"&");
    let start = if rest.starts_with(b"l:") {
        2
    } else {
        usize::from(option)
    };
    let len = ident_len(&rest[start..]);
    let (var, written) = (&rest[start..start + len], &rest[..start + len]);
    if len == 0 || rest.get(start + len) == Some(&b':') {
        return None;
    }
    let after = super::trim_ascii(&rest[start + len..]);
    let (op, op_len) = match after {
        [b'.', b'.', b'=', ..] => (b'.', 3),
        [op @ (b'+' | b'-' | b'*' | b'/' | b'%' | b'.'), b'=', ..] => (*op, 2),
        [b'=', next, ..] if !matches!(next, b'=' | b'~') => (b'=', 1),
        _ => return None,
    };
    let rhs = parse_expr(&after[op_len..], env)?;
    let slot = if option {
        None
    } else if op == b'=' {
        Some(env.intern(var)?)
    } else {
        Some(env.local(var)?)
    };
    Some(LetLocal {
        slot,
        name: nul_box(written),
        op,
        rhs,
    })
}

pub(super) struct EvalCtx {
    /// `MAX_LOCALS` slots; garbage collection reads them too (`set_ref_in_slots`).
    pub(super) locals: *mut Value,
    /// The call's argument array; every parameter without a default is present.
    pub(super) args: *const Value,
}

/// # Safety
/// `out` is writable; `s` is NUL-terminated.
unsafe fn set_string(out: *mut Value, s: &[u8]) {
    // SAFETY: `p` has room for `s`, terminator included; caller passes a writable `out`.
    unsafe {
        let p = crate::allocation::xmalloc(s.len()).cast::<u8>();
        ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
        (*out).kind = STRING;
        (*out).lock = 0;
        (*out).data.string = p;
    }
}

/// # Safety
/// `name` is NUL-terminated.
unsafe fn undefined(name: &[u8]) {
    // SAFETY: Message and `name` are NUL-terminated.
    unsafe {
        crate::value::typval_retired::reovim_value_string_error(
            c"E121: Undefined variable: %s".as_ptr().cast(),
            name.as_ptr(),
        );
    }
}

/// `value_number` with its error flag; clears `v`.
pub(super) fn take_number(v: &mut Value) -> Option<i64> {
    TypvalMut::from_mut(v).take_number()
}

/// Evaluates `expr` into `out`; `false` where `eval1` would return FAIL.
///
/// # Safety
/// Main editor thread, inside the call whose slots and arguments `ctx` borrows;
/// `out` is writable and is left initialized only on success.
#[inline(never)]
pub(super) unsafe fn eval(ctx: &mut EvalCtx, expr: &Expr, out: *mut Value) -> bool {
    // SAFETY: `ctx`, `out` and the evaluator host are valid on the editor thread; every
    // temporary `Value` is initialized by `eval` before it is read or cleared.
    unsafe {
        match expr {
            // eval0: trailing text is E488, a failure with no message of its own E15.
            Expr::Raw(src) => with_mut_cstr(src, |start| {
                let mut arg = EvalArg::parsing();
                arg.flags = 1;
                let (did, called) = (*hosts::did_emsg_ptr(), hosts::called_emsg());
                let mut p = start;
                let ok = reovim_eval1(&mut p, out, &mut arg) != 0;
                let p = crate::text::reovim_text_skipwhite(p);
                let trailing = ok && !super::eval_host::ends_command(i32::from(*p));
                if ok && !trailing {
                    return true;
                }
                if trailing {
                    entry_tv_clear(out);
                }
                if !vars::retired::reovim_evaluator_aborting()
                    && *hosts::did_emsg_ptr() == did
                    && hosts::called_emsg() == called
                {
                    let (msg, at) = if trailing {
                        (super::eval_host::trailing_arg(), p)
                    } else {
                        (super::eval_host::invexpr(), start)
                    };
                    (crate::value::typval_retired::reovim_value_string_error)(msg, at);
                }
                false
            }),
            Expr::Int(n) => {
                TypvalMut::from_mut(&mut *out).set_number(*n);
                true
            }
            Expr::Str(s) => {
                set_string(out, s);
                true
            }
            Expr::Local(slot, name) => {
                let v = &*ctx.locals.add(usize::from(*slot));
                if v.kind == UNKNOWN {
                    undefined(name);
                    return false;
                }
                entry_tv_copy(v, out);
                true
            }
            Expr::Arg(i) => {
                entry_tv_copy(ctx.args.add(usize::from(*i)), out);
                true
            }
            Expr::VimVar(i) => {
                TypvalMut::from_mut(&mut *out).set_number(vars::retired::entry_get_vim_var_nr(*i));
                true
            }
            Expr::Leader(op, rhs) => {
                if !eval(ctx, rhs, out) {
                    return false;
                }
                let lead = [*op];
                let mut end = lead.as_ptr().add(1);
                reovim_eval7_leader(out, false, lead.as_ptr(), &mut end) != 0
            }
            Expr::Logic(and, lhs, rhs) => {
                let mut v = super::empty_value();
                if !eval(ctx, lhs, &mut v) {
                    return false;
                }
                let Some(mut result) = take_number(&mut v).map(|n| n != 0) else {
                    return false;
                };
                // eval2/eval3: the right side runs only when it can change the result.
                if result == *and {
                    if !eval(ctx, rhs, &mut v) {
                        return false;
                    }
                    let Some(n) = take_number(&mut v) else {
                        return false;
                    };
                    result = n != 0;
                }
                TypvalMut::from_mut(&mut *out).set_number(i64::from(result));
                true
            }
            Expr::Arith(op, lhs, rhs) => {
                if !eval(ctx, lhs, out) {
                    return false;
                }
                let (op, kind) = (*op, (*out).kind);
                // eval5 rejects a wrong left operand before evaluating the right one.
                let left_ok = match arith_left_check(op, kind) {
                    LeftOperandCheck::None => true,
                    LeftOperandCheck::String => crate::value::expression::reovim_tv_check_str(out),
                    LeftOperandCheck::Number => crate::value::expression::reovim_tv_check_num(out),
                };
                if !left_ok {
                    entry_tv_clear(out);
                    return false;
                }
                let mut b = super::empty_value();
                if !eval(ctx, rhs, &mut b) {
                    entry_tv_clear(out);
                    return false;
                }
                let ok = match op {
                    b'.' => crate::value::expression::reovim_eval_concat_str(out, &mut b) != 0,
                    b'+' if kind == BLOB && b.kind == BLOB => {
                        crate::value::expression::reovim_eval_addblob(out, &mut b);
                        true
                    }
                    b'+' if kind == LIST && b.kind == LIST => {
                        crate::value::expression::reovim_eval_addlist(out, &mut b) != 0
                    }
                    b'+' | b'-' => reovim_eval_addsub_number(out, &mut b, i32::from(op)) != 0,
                    // eval_multdiv_number releases both operands itself.
                    _ => return reovim_eval_multdiv_number(out, &mut b, i32::from(op)) != 0,
                };
                if ok {
                    entry_tv_clear(&mut b);
                }
                ok
            }
            Expr::Cmp(kind, ic, lhs, rhs) => {
                if !eval(ctx, lhs, out) {
                    return false;
                }
                let mut b = super::empty_value();
                if !eval(ctx, rhs, &mut b) {
                    entry_tv_clear(out);
                    return false;
                }
                let ok = reovim_typval_compare(out, &mut b, *kind, cmp_ic(*ic)) != 0;
                entry_tv_clear(&mut b);
                ok
            }
            Expr::OptIc => {
                TypvalMut::from_mut(&mut *out)
                    .set_number(i64::from(*super::eval_host::ignorecase()));
                true
            }
            Expr::Call { def, name, args } => {
                let mut argv = [super::empty_value(); MAX_CALL_ARGS + 1];
                for (i, arg) in args.iter().enumerate() {
                    if !eval(ctx, arg, &mut argv[i]) {
                        argv[..i].iter_mut().for_each(|v| entry_tv_clear(v));
                        if !vars::retired::reovim_evaluator_aborting() {
                            let msg = c"E116: Invalid arguments for function %s";
                            super::eval_host::function_error(msg.as_ptr().cast(), name.as_ptr());
                        }
                        return false;
                    }
                }
                invoke(ctx, *def, name, &mut argv, args.len(), out)
            }
            Expr::Regex {
                kind,
                ic,
                def,
                subject,
                pat,
                prog,
            } => {
                if !eval(ctx, subject, out) {
                    return false;
                }
                // Other subjects take the generic path (List items, conversion errors).
                if !matches!((*out).kind, STRING | NUMBER) {
                    let mut argv = [super::empty_value(); MAX_CALL_ARGS + 1];
                    argv[0] = ptr::read(out);
                    set_string(&mut argv[1], pat);
                    if *kind == 0 {
                        return invoke(ctx, *def, b"match\0", &mut argv, 2, out);
                    }
                    *out = argv[0];
                    let ok = reovim_typval_compare(out, &mut argv[1], *kind, cmp_ic(*ic)) != 0;
                    entry_tv_clear(&mut argv[1]);
                    return ok;
                }
                let mut buf = [0u8; 65];
                let text = crate::value::reovim_tv_get_string_buf_chk(out, buf.as_mut_ptr());
                let text = if text.is_null() {
                    c"".as_ptr().cast()
                } else {
                    text
                };
                let found = regex_find(pat, prog, text, cmp_ic(*ic));
                entry_tv_clear(out);
                TypvalMut::from_mut(&mut *out).set_number(regex_result_number(*kind, found));
                true
            }
        }
    }
}

/// Determines which type check (if any) `eval5` requires on the left operand of `+`/`-`/`.`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftOperandCheck {
    None,
    Number,
    String,
}

#[inline]
const fn arith_left_check(op: u8, kind: i32) -> LeftOperandCheck {
    if matches!(op, b'+' | b'-' | b'.')
        && (op != b'+' || !matches!(kind, LIST | BLOB))
        && (op == b'.' || kind != FLOAT)
    {
        if op == b'.' {
            LeftOperandCheck::String
        } else {
            LeftOperandCheck::Number
        }
    } else {
        LeftOperandCheck::None
    }
}

/// Converts a regex match outcome into the Vimscript numeric return value for `match()`/`=~`/`!~`.
#[inline]
const fn regex_result_number(kind: i32, found: Option<i64>) -> i64 {
    match (kind, found) {
        (0, Some(start)) => start,
        (0, None) => -1,
        (kind, found) => (found.is_some() != (kind == 8)) as i64,
    }
}

/// `#`/`?` suffix, else `'ignorecase'`.
///
/// # Safety
/// `e` is the live evaluator host.
unsafe fn cmp_ic(ic: u8) -> bool {
    match ic {
        b'#' => false,
        b'?' => true,
        // SAFETY: Caller passes the live evaluator host.
        _ => unsafe { *super::eval_host::ignorecase() != 0 },
    }
}

/// `pattern_match`/`find_some_match` with the program kept in `prog`: byte offset of
/// the first match in `text`.
///
/// # Safety
/// `e` is the live evaluator host; `pat` and `text` are NUL-terminated.
#[inline(never)]
unsafe fn regex_find(pat: &[u8], prog: &CachedRegex, text: *const u8, ic: bool) -> Option<i64> {
    // SAFETY: 'cpoptions' is emptied around compile and exec as both callers do, then
    // restored; the engine may replace the program, so it is stored back after exec.
    unsafe {
        let saved = *super::eval_host::cpoptions();
        *super::eval_host::cpoptions() = super::eval_host::empty_option();
        let revision = if prog.may_use_previous_sub {
            crate::regex::previous_substitution_revision()
        } else {
            0
        };
        let key = (crate::regex::compile_engine_option(), revision);
        let mut program = prog.program.get();
        if program.is_null() || prog.key.get() != key {
            if !program.is_null() {
                crate::regex::boundaries::reovim_regex_free_program(program.cast());
            }
            program = crate::regex::reovim_vim_regcomp(pat.as_ptr(), 3).cast();
            prog.key.set(key);
        }
        let mut found = None;
        if !program.is_null() {
            let mut reg = RegMatch::new(program, ic);
            if crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(reg).cast(),
                text,
                0,
            ) {
                found = Some(reg.start[0].offset_from(text) as i64);
            }
            program = reg.program;
        }
        prog.program.set(program);
        *super::eval_host::cpoptions() = saved;
        found
    }
}

/// `get_func_tv` after its arguments are evaluated: `call_func`, then the `eval_func`
/// abort check. Clears `argv[..n]`.
///
/// # Safety
/// Same contract as [`eval`]; `argv[..n]` is initialized and a non-null `def` is a
/// builtin table entry.
#[inline(never)]
unsafe fn invoke(
    ctx: &mut EvalCtx,
    def: *const Builtin,
    name: &[u8],
    argv: &mut [Value; MAX_CALL_ARGS + 1],
    n: usize,
    out: *mut Value,
) -> bool {
    use super::super::retired::{function_arguments, reovim_user_testing};
    // get_func_tv: under v:testing, test_garbagecollect_now() marks the arguments of
    // calls in progress through `funcargs`.
    // SAFETY: Editor thread; `argv` outlives the call and its entries are popped after it.
    unsafe {
        let testing = reovim_user_testing();
        if testing {
            let fa = function_arguments();
            if (*fa).itemsize == 0 {
                (*fa).itemsize = size_of::<*mut Value>() as i32;
                (*fa).growsize = 50;
            }
            for arg in argv.iter_mut().take(n) {
                garray::grow(fa, 1);
                *(*fa).data.cast::<*mut Value>().add((*fa).len as usize) = arg;
                (*fa).len += 1;
            }
        }
        let ok = invoke_call(ctx, def, name, argv, n, out);
        if testing {
            (*function_arguments()).len -= n as i32;
        }
        ok
    }
}

/// # Safety
/// Same contract as [`invoke`].
unsafe fn invoke_call(
    _ctx: &mut EvalCtx,
    def: *const Builtin,
    name: &[u8],
    argv: &mut [Value; MAX_CALL_ARGS + 1],
    n: usize,
    out: *mut Value,
) -> bool {
    // SAFETY: `argv[..n]` is initialized and `argv[n]` is the terminator slot.
    unsafe {
        let ok = if def.is_null() {
            let line = super::eval_host::cursor_line();
            let mut exec = FuncExec {
                firstline: line,
                lastline: line,
                ..FuncExec::evaluated()
            };
            let argc = n as i32;
            call_func(name.as_ptr(), -1, out, argc, argv.as_mut_ptr(), &mut exec) == 1
        } else {
            // call_func's builtin branch: the result defaults to 0, then call_internal_func.
            TypvalMut::from_mut(&mut *out).set_number(0);
            argv[n].kind = UNKNOWN;
            ((*def).function)(argv.as_mut_ptr(), out, (*def).data);
            retired::update_force_abort();
            true
        };
        argv[..n].iter_mut().for_each(|v| entry_tv_clear(v));
        // eval_func: an error that aborts, or an uncaught exception, fails the expression.
        if vars::retired::reovim_evaluator_aborting() {
            if ok {
                entry_tv_clear(out);
            }
            return false;
        }
        ok
    }
}

/// `:let` into a slot, as `ex_let` + `set_var_lval` would assign `l:name`.
///
/// # Safety
/// Same contract as [`eval`].
#[inline(never)]
pub(super) unsafe fn assign(ctx: &mut EvalCtx, let_: &LetLocal) {
    // SAFETY: Slot values are initialized or UNKNOWN; `val` and `cur` are initialized
    // by `eval`/`entry_tv_copy` before they are read or cleared.
    unsafe {
        let mut val = super::empty_value();
        if !eval(ctx, &let_.rhs, &mut val) {
            return;
        }
        let Some(slot) = let_.slot else {
            let op = [let_.op, 0];
            with_mut_cstr(&let_.name, |name| {
                vars::reovim_vars_let_option(name, &mut val, false, ptr::null(), op.as_ptr());
            });
            entry_tv_clear(&mut val);
            return;
        };
        let target = &mut *ctx.locals.add(usize::from(slot));
        if let_.op == b'=' {
            // set_var_const: a Funcref needs a scoped or uppercase name (E704/E705).
            if matches!(val.kind, FUNC | PARTIAL)
                && reovim_var_wrong_func_name(let_.name.as_ptr(), target.kind == UNKNOWN)
            {
                entry_tv_clear(&mut val);
                return;
            }
            entry_tv_clear(target);
            *target = val;
            target.lock = 0;
            return;
        }
        if target.kind == UNKNOWN {
            undefined(&let_.name);
        } else {
            let mut cur = super::empty_value();
            entry_tv_copy(target, &mut cur);
            let op = [let_.op, 0];
            if crate::value::expression::executor::entry_eexe_mod_op(&mut cur, &val, op.as_ptr())
                == 1
            {
                entry_tv_clear(target);
                *target = cur;
            } else {
                entry_tv_clear(&mut cur);
            }
        }
        entry_tv_clear(&mut val);
    }
}

#[cfg(test)]
mod userfunc_expr_safe_tests {
    use super::{
        BLOB, FLOAT, LIST, LeftOperandCheck, NUMBER, STRING, arith_left_check, regex_result_number,
    };

    #[test]
    fn arith_left_check_and_regex_result_match_vimscript_rules() {
        assert_eq!(arith_left_check(b'.', STRING), LeftOperandCheck::String);
        assert_eq!(arith_left_check(b'.', FLOAT), LeftOperandCheck::String);
        assert_eq!(arith_left_check(b'+', NUMBER), LeftOperandCheck::Number);
        assert_eq!(arith_left_check(b'+', LIST), LeftOperandCheck::None);
        assert_eq!(arith_left_check(b'+', BLOB), LeftOperandCheck::None);
        assert_eq!(arith_left_check(b'+', FLOAT), LeftOperandCheck::None);
        assert_eq!(arith_left_check(b'-', FLOAT), LeftOperandCheck::None);
        assert_eq!(arith_left_check(b'-', NUMBER), LeftOperandCheck::Number);
        assert_eq!(arith_left_check(b'*', NUMBER), LeftOperandCheck::None);

        assert_eq!(regex_result_number(0, Some(3)), 3);
        assert_eq!(regex_result_number(0, None), -1);
        assert_eq!(regex_result_number(7, Some(0)), 1);
        assert_eq!(regex_result_number(7, None), 0);
        assert_eq!(regex_result_number(8, Some(0)), 0);
        assert_eq!(regex_result_number(8, None), 1);
    }
}
