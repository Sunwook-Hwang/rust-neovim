//! Pre-parsed expressions for `userfunc_vm` (RS-044 stage 2).
//!
//! When every `:let`/`:call`/`:return`/`:if`/`:while` expression of a function
//! parses into [`Expr`], its `l:` variables live in stack slots and each operator
//! runs through the primitive `eval1` would use (`typval_compare`,
//! `eval_addsub_number`, `eexe_mod_op`, ...). Anything outside the subset makes
//! the parser return `None`, and the function keeps the stage-1 source-text path.

use super::*;
use crate::value::expression::safe_tv;
use core::cell::Cell;
use core::ffi::{CStr, c_void};
use reovim_base::globals_retired::regex_program_embeds_state;
use reovim_features::safe_facade::TypvalMut;
use std::ffi::CString;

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
    options: Cell<reovim_base::globals_retired::RegexCompileKey>,
    /// The program holds other editor state and serves one call only.
    embeds_state: Cell<bool>,
}

impl CachedRegex {
    fn new() -> Self {
        Self {
            program: Cell::new(ptr::null_mut()),
            options: Cell::default(),
            embeds_state: Cell::new(false),
        }
    }
}

impl Drop for CachedRegex {
    fn drop(&mut self) {
        let p = self.program.get();
        if !p.is_null() {
            // SAFETY: `p` came from `regex_compile` and only this node holds it.
            unsafe {
                crate::regex::boundaries::reovim_regex_free_program(p.cast());
            }
        }
    }
}

/// Built-in `v:` integer variables handled directly by the slot VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum VimVarKind {
    Count = 0,
    Count1 = 1,
    Version = 8,
    Lnum = 9,
}

pub(super) enum Expr {
    /// NUL-terminated source text, evaluated by `eval1` (functions outside the subset).
    Raw(Box<[u8]>),
    Int(i64),
    /// NUL-terminated string literal.
    Str(CString),
    /// Slot and the NUL-terminated name as written (for E121).
    Local(u8, Box<[u8]>),
    Arg(u8),
    VimVar(VimVarKind),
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
    /// Builtin when `def` is `Some`, else a user function; `name` is NUL-terminated.
    Call {
        def: Option<&'static Builtin>,
        name: Box<[u8]>,
        args: Box<[Expr]>,
        /// How many `eval7` calls are open around this call in the source text.
        depth: i32,
    },
    /// `subject =~ 'pat'`, `!~` (`kind` 7/8, case mode as in `Cmp`), or `match(subject,
    /// 'pat')` (`kind` 0, `def` is `match`).
    Regex {
        kind: i32,
        ic: u8,
        def: Option<&'static Builtin>,
        subject: Box<Expr>,
        pat: CString,
        prog: CachedRegex,
    },
}

pub(super) struct CompileEnv<'a> {
    /// Parameters without a default value, in order (`a:name` reads `args[i]`).
    pub(super) params: Vec<&'a [u8]>,
    locals: Vec<&'a [u8]>,
    builtin_calls: Vec<&'a [u8]>,
    /// The deepest `eval7` nesting of any expression parsed so far.
    pub(super) max_depth: i32,
}

impl<'a> CompileEnv<'a> {
    pub(super) fn new(params: Vec<&'a [u8]>) -> Self {
        Self {
            params,
            locals: Vec::new(),
            builtin_calls: Vec::new(),
            max_depth: 0,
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
    /// `eval7` calls open at `pos`.
    depth: i32,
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
                def: None,
                subject,
                prog: CachedRegex::new(),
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
            _ => {
                self.depth += 1;
                self.env.max_depth = self.env.max_depth.max(self.depth);
                let operand = self.primary();
                self.depth -= 1;
                operand
            }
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
        Some(Expr::Str(CString::new(out).ok()?))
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
                    b"count" => Some(Expr::VimVar(VimVarKind::Count)),
                    b"count1" => Some(Expr::VimVar(VimVarKind::Count1)),
                    b"version" => Some(Expr::VimVar(VimVarKind::Version)),
                    b"lnum" => Some(Expr::VimVar(VimVarKind::Lnum)),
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
                def: None,
                name,
                args,
                depth: self.depth,
            });
        }
        if !PURE_BUILTINS.contains(&ident) {
            return None;
        }
        let cname = CStr::from_bytes_with_nul(&name).ok()?;
        let def = lookup_builtin(cname)?;
        if args.len() < usize::from(def.min) || args.len() > usize::from(def.max) {
            return None;
        }
        self.env.builtin_calls.push(ident);
        if let (b"match", [_, Expr::Str(_)]) = (ident, args.as_slice()) {
            let Some(Expr::Str(pat)) = args.pop() else {
                return None;
            };
            let subject = Box::new(args.pop()?);
            let prog = CachedRegex::new();
            return Some(Expr::Regex {
                kind: 0,
                ic: 0,
                def: Some(def),
                subject,
                pat,
                prog,
            });
        }
        let args = args.into_boxed_slice();
        Some(Expr::Call {
            def: Some(def),
            name,
            args,
            depth: self.depth,
        })
    }
}

/// Parses a whole `:call`/`:return`/`:if` argument; a trailing `"` comment is allowed.
/// `depth` is 0, or -1 for `:call`, whose function name `eval7` does not read.
#[inline(never)]
pub(super) fn parse_expr<'a>(src: &'a [u8], env: &mut CompileEnv<'a>, depth: i32) -> Option<Expr> {
    let mut p = Parser {
        src,
        pos: 0,
        depth,
        env,
    };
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
    let rhs = parse_expr(&after[op_len..], env, 0)?;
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

fn lookup_builtin(name: &CStr) -> Option<&'static Builtin> {
    // SAFETY: `name` is NUL-terminated; `builtin_lookup` returns null or a static `Builtin` entry.
    unsafe { vars::retired::builtin_lookup(name.as_ptr().cast()).as_ref() }
}

pub(super) struct EvalCtx<'a> {
    /// `MAX_LOCALS` slots; garbage collection reads them too (`set_ref_in_slots`).
    locals: &'a mut [Value; MAX_LOCALS],
    /// The call's argument array; every parameter without a default is present.
    args: &'a [Value],
}

impl<'a> EvalCtx<'a> {
    pub(super) fn new(locals: &'a mut [Value; MAX_LOCALS], args: &'a [Value]) -> Self {
        Self { locals, args }
    }
}

fn set_str_value(out: &mut Value, text: &CStr) {
    safe_tv::set_string_bytes(out, text.to_bytes());
    out.lock = 0;
}

fn emit_undefined(name: &[u8]) {
    let cname = CStr::from_bytes_with_nul(name).unwrap_or(c"");
    safe_tv::emit_string_error(c"E121: Undefined variable: %s", cname);
}

/// `value_number` with its error flag; clears `v`.
pub(super) fn take_number(v: &mut Value) -> Option<i64> {
    TypvalMut::from_mut(v).take_number()
}

fn eval_raw_expr(src: &[u8], out: &mut Value) -> bool {
    with_mut_cstr(src, |start| {
        let mut arg = EvalArg::parsing();
        arg.flags = 1;
        let (did, called) = (
            reovim_base::editor_globals::did_emsg(),
            reovim_base::editor_globals::called_emsg(),
        );
        let mut p = start;
        // SAFETY: `start` is NUL-terminated for `reovim_eval1`, and `out` is a valid writable `Value`.
        unsafe {
            let ok = reovim_eval1(&mut p, out, &mut arg) != 0;
            let p = crate::text::reovim_text_skipwhite(p);
            let trailing = ok && !super::eval_host::ends_command(i32::from(*p));
            if ok && !trailing {
                return true;
            }
            if trailing {
                TypvalMut::from_mut(out).clear();
            }
            if !safe_tv::is_aborting()
                && reovim_base::editor_globals::did_emsg() == did
                && reovim_base::editor_globals::called_emsg() == called
            {
                let (msg, at) = if trailing {
                    (c"E488: Trailing characters: %s", p)
                } else {
                    (c"E15: Invalid expression: \"%s\"", start)
                };
                safe_tv::emit_string_error(msg, CStr::from_ptr(at.cast()));
            }
            false
        }
    })
}

fn eval_vim_var(var: VimVarKind) -> i64 {
    vars::vim_var_number(var as i32)
}

fn eval_leader(op: u8, out: &mut Value) -> bool {
    use crate::value::expression::evaluator::{UnaryValue, apply_unary_leaders};
    let initial = if let Some(f) = safe_tv::as_float(out) {
        UnaryValue::Float(f)
    } else {
        let (n, error) = safe_tv::get_number_checked(out);
        if error {
            TypvalMut::from_mut(out).clear();
            return false;
        }
        UnaryValue::Number(n)
    };
    let (result, _) = apply_unary_leaders(&[op], initial, false);
    TypvalMut::from_mut(out).clear();
    match result {
        UnaryValue::Float(f) => safe_tv::set_float(out, f),
        UnaryValue::Number(n) => TypvalMut::from_mut(out).set_number(n),
    }
    true
}

fn eval_arith_binop(op: u8, kind: i32, out: &mut Value, rhs: &mut Value) -> bool {
    let ok = match op {
        b'.' => {
            let frame = crate::value::expression::ExpressionFrame::new();
            crate::value::expression::eval_concat_str(&frame, out, rhs) != 0
        }
        b'+' if kind == BLOB && rhs.kind == BLOB => {
            crate::value::expression::eval_addblob(out, rhs);
            true
        }
        b'+' if kind == LIST && rhs.kind == LIST => {
            crate::value::expression::eval_addlist(out, rhs) != 0
        }
        b'+' | b'-' => eval_addsub_number_val(out, rhs, i32::from(op)) != 0,
        // eval_multdiv_number releases both operands itself.
        _ => return eval_multdiv_number_val(out, rhs, i32::from(op)) != 0,
    };
    if ok {
        TypvalMut::from_mut(rhs).clear();
    }
    ok
}

/// Evaluates `expr` into `out`; `false` where `eval1` would return FAIL.
#[inline(never)]
pub(super) fn eval(ctx: &mut EvalCtx<'_>, expr: &Expr, out: &mut Value) -> bool {
    match expr {
        // eval0: trailing text is E488, a failure with no message of its own E15.
        Expr::Raw(src) => eval_raw_expr(src, out),
        Expr::Int(n) => {
            TypvalMut::from_mut(out).set_number(*n);
            true
        }
        Expr::Str(s) => {
            set_str_value(out, s);
            true
        }
        Expr::Local(slot, name) => {
            let v = &ctx.locals[usize::from(*slot)];
            if v.kind == UNKNOWN {
                emit_undefined(name);
                return false;
            }
            super::tv_copy(v, out);
            true
        }
        Expr::Arg(i) => {
            let Some(arg) = ctx.args.get(usize::from(*i)) else {
                return false;
            };
            super::tv_copy(arg, out);
            true
        }
        Expr::VimVar(var) => {
            TypvalMut::from_mut(out).set_number(eval_vim_var(*var));
            true
        }
        Expr::Leader(op, rhs) => eval(ctx, rhs, out) && eval_leader(*op, out),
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
            TypvalMut::from_mut(out).set_number(i64::from(result));
            true
        }
        Expr::Arith(op, lhs, rhs) => {
            if !eval(ctx, lhs, out) {
                return false;
            }
            let (op, kind) = (*op, out.kind);
            // eval5 rejects a wrong left operand before evaluating the right one.
            let left_ok = match arith_left_check(op, kind) {
                LeftOperandCheck::None => true,
                LeftOperandCheck::String => safe_tv::check_str(out),
                LeftOperandCheck::Number => safe_tv::check_num(out),
            };
            if !left_ok {
                TypvalMut::from_mut(out).clear();
                return false;
            }
            let mut b = super::empty_value();
            if !eval(ctx, rhs, &mut b) {
                TypvalMut::from_mut(out).clear();
                return false;
            }
            eval_arith_binop(op, kind, out, &mut b)
        }
        Expr::Cmp(kind, ic, lhs, rhs) => {
            if !eval(ctx, lhs, out) {
                return false;
            }
            let mut b = super::empty_value();
            if !eval(ctx, rhs, &mut b) {
                TypvalMut::from_mut(out).clear();
                return false;
            }
            let ok = super::tv_compare(out, &mut b, *kind, cmp_ic(*ic));
            TypvalMut::from_mut(&mut b).clear();
            ok
        }
        Expr::OptIc => {
            TypvalMut::from_mut(out).set_number(i64::from(super::host_ignorecase()));
            true
        }
        Expr::Call {
            def,
            name,
            args,
            depth,
        } => {
            let mut argv = [super::empty_value(); MAX_CALL_ARGS + 1];
            for (i, arg) in args.iter().enumerate() {
                if !eval(ctx, arg, &mut argv[i]) {
                    argv[..i]
                        .iter_mut()
                        .for_each(|v| TypvalMut::from_mut(v).clear());
                    if !crate::value::expression::safe_tv::is_aborting() {
                        let cname = CStr::from_bytes_with_nul(name).unwrap_or(c"");
                        super::emit_funcname_error(
                            c"E116: Invalid arguments for function %s",
                            cname,
                        );
                    }
                    return false;
                }
            }
            let _nested = super::parser::ParserRecurseGuard::add(*depth);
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
            if !matches!(out.kind, STRING | NUMBER) {
                let mut argv = [super::empty_value(); MAX_CALL_ARGS + 1];
                argv[0] = *out;
                set_str_value(&mut argv[1], pat);
                if *kind == 0 {
                    return invoke(ctx, *def, b"match\0", &mut argv, 2, out);
                }
                *out = argv[0];
                let ok = super::tv_compare(out, &mut argv[1], *kind, cmp_ic(*ic));
                TypvalMut::from_mut(&mut argv[1]).clear();
                return ok;
            }
            let mut buf = [0u8; 65];
            let text = safe_tv::get_string_buf(out, &mut buf).unwrap_or(c"");
            let found = regex_find(pat, prog, text, cmp_ic(*ic));
            TypvalMut::from_mut(out).clear();
            TypvalMut::from_mut(out).set_number(regex_result_number(*kind, found));
            true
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
fn cmp_ic(ic: u8) -> bool {
    match ic {
        b'#' => false,
        b'?' => true,
        _ => super::host_ignorecase(),
    }
}

/// `pattern_match`/`find_some_match` with the program kept in `prog`: byte offset of
/// the first match in `text`.
#[inline(never)]
fn regex_find(pat: &CStr, prog: &CachedRegex, text: &CStr, ic: bool) -> Option<i64> {
    let text_ptr = text.as_ptr().cast::<u8>();
    // SAFETY: 'cpoptions' is emptied around compile and exec, then restored; updated `program` is stored back.
    unsafe {
        let _blank_cpo = reovim_base::option_values::CPOPTIONS.blank();
        let options = crate::regex::compile_options_key();
        let mut program = prog.program.get();
        if program.is_null() || prog.embeds_state.get() || prog.options.get() != options {
            if !program.is_null() {
                crate::regex::boundaries::reovim_regex_free_program(program.cast());
            }
            program = crate::regex::reovim_vim_regcomp(pat.as_ptr().cast(), 3).cast();
            prog.options.set(options);
            prog.embeds_state.set(regex_program_embeds_state());
        }
        let mut found = None;
        if !program.is_null() {
            let mut reg = RegMatch::new(program, ic);
            if crate::regex::boundaries::reovim_regex_exec_newlines(
                ptr::addr_of_mut!(reg).cast(),
                text_ptr,
                0,
            ) {
                found = Some(reg.start[0].offset_from(text_ptr) as i64);
            }
            if reg.program != program {
                // Execution gave up with E363 and compiled the pattern for the other engine. nvim
                // starts from the pattern on every use, so the error comes again next time.
                program = reg.program;
                prog.embeds_state.set(true);
            }
        }
        prog.program.set(program);

        found
    }
}

/// RAII guard pushing active call arguments onto `funcargs` under `v:testing` and popping on drop.
struct TestingFuncArgsGuard(usize);

impl TestingFuncArgsGuard {
    fn push(argv: &mut [Value], n: usize) -> Option<Self> {
        use super::super::retired::{function_arguments, reovim_user_testing};
        if !reovim_user_testing() {
            return None;
        }
        // SAFETY: Editor thread; `argv` outlives this guard and entries are popped on drop.
        unsafe {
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
        Some(Self(n))
    }
}

impl Drop for TestingFuncArgsGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` entries were pushed to `function_arguments()` by `TestingFuncArgsGuard::push`.
        unsafe {
            (*super::super::retired::function_arguments()).len -= self.0 as i32;
        }
    }
}

/// `get_func_tv` after its arguments are evaluated: `call_func`, then the `eval_func`
/// abort check. Clears `argv[..n]`.
#[inline(never)]
fn invoke(
    ctx: &mut EvalCtx<'_>,
    def: Option<&Builtin>,
    name: &[u8],
    argv: &mut [Value; MAX_CALL_ARGS + 1],
    n: usize,
    out: &mut Value,
) -> bool {
    // get_func_tv: under v:testing, test_garbagecollect_now() marks the arguments of
    // calls in progress through `funcargs`.
    let _testing_guard = TestingFuncArgsGuard::push(argv, n);
    invoke_call(ctx, def, name, argv, n, out)
}

fn invoke_call(
    _ctx: &mut EvalCtx<'_>,
    def: Option<&Builtin>,
    name: &[u8],
    argv: &mut [Value; MAX_CALL_ARGS + 1],
    n: usize,
    out: &mut Value,
) -> bool {
    let ok = match def {
        None => {
            let line = super::eval_host::cursor_line();
            let mut exec = FuncExec {
                firstline: line,
                lastline: line,
                ..FuncExec::evaluated()
            };
            let argc = n as i32;
            // SAFETY: `name` is NUL-terminated and `argv[..n]` holds `argc` initialized `Value`s.
            unsafe { call_func(name.as_ptr(), -1, out, argc, argv.as_mut_ptr(), &mut exec) == 1 }
        }
        Some(def) => {
            // call_func's builtin branch: the result defaults to 0, then call_internal_func.
            TypvalMut::from_mut(out).set_number(0);
            argv[n].kind = UNKNOWN;
            // SAFETY: `argv[..n]` is initialized, `argv[n]` is `UNKNOWN`, and `def` is static.
            unsafe { (def.function)(argv.as_mut_ptr(), out, def.data) };
            crate::value::expression::safe_tv::update_force_abort();
            true
        }
    };
    argv[..n]
        .iter_mut()
        .for_each(|v| TypvalMut::from_mut(v).clear());
    // eval_func: an error that aborts, or an uncaught exception, fails the expression.
    if crate::value::expression::safe_tv::is_aborting() {
        if ok {
            TypvalMut::from_mut(out).clear();
        }
        return false;
    }
    ok
}

fn is_wrong_slot_funcref_name(name: &[u8]) -> bool {
    // `CompileEnv::intern` only admits lowercase/underscore `l:` or unscoped names without `#`,
    // so `requires_capital_funcref_name` always rejects assigning a Funcref with E704.
    let cname = CStr::from_bytes_with_nul(name).unwrap_or(c"");
    if crate::value::expression::evaluator::requires_capital_funcref_name(cname.to_bytes()) {
        safe_tv::emit_string_error(
            c"E704: Funcref variable name must start with a capital: %s",
            cname,
        );
        true
    } else {
        false
    }
}

/// `:let` into a slot, as `ex_let` + `set_var_lval` would assign `l:name`.
#[inline(never)]
pub(super) fn assign(ctx: &mut EvalCtx<'_>, let_: &LetLocal) {
    let mut val = super::empty_value();
    if !eval(ctx, &let_.rhs, &mut val) {
        return;
    }
    let Some(slot) = let_.slot else {
        let op = [let_.op, 0];
        let mode = vars::LetMode {
            // `let_.name` is what stood before the operator: all of it has to be the option.
            endchars: Some(b"\0"),
            op: CStr::from_bytes_with_nul(&op).ok(),
            ..vars::LetMode::PLAIN
        };
        let name = CStr::from_bytes_until_nul(&let_.name).unwrap_or_default();
        vars::let_option(&mut Cursor::new(name), &val, &mode);
        TypvalMut::from_mut(&mut val).clear();
        return;
    };
    let target = &mut ctx.locals[usize::from(slot)];
    if let_.op == b'=' {
        // set_var_const: a Funcref needs a scoped or uppercase name (E704/E705).
        if matches!(val.kind, FUNC | PARTIAL) && is_wrong_slot_funcref_name(&let_.name) {
            TypvalMut::from_mut(&mut val).clear();
            return;
        }
        TypvalMut::from_mut(target).clear();
        *target = val;
        target.lock = 0;
        return;
    }
    if target.kind == UNKNOWN {
        emit_undefined(&let_.name);
    } else {
        let mut cur = super::empty_value();
        super::tv_copy(target, &mut cur);
        let op = [let_.op, 0];
        // SAFETY: `cur` and `val` are initialized `Value`s and `op` is NUL-terminated.
        let ok = unsafe {
            crate::value::expression::executor::entry_eexe_mod_op(&mut cur, &val, op.as_ptr()) == 1
        };
        if ok {
            TypvalMut::from_mut(target).clear();
            *target = cur;
        } else {
            TypvalMut::from_mut(&mut cur).clear();
        }
    }
    TypvalMut::from_mut(&mut val).clear();
}

#[cfg(test)]
mod userfunc_expr_safe_tests {
    use super::{
        BLOB, CompileEnv, FLOAT, LIST, LeftOperandCheck, NUMBER, STRING, Value, arith_left_check,
        eval_leader, parse_let, regex_result_number,
    };
    use crate::value::ScalarSnapshot;
    use crate::value::expression::evaluator::requires_capital_funcref_name;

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

    #[test]
    fn eval_leader_handles_numeric_and_float_values_safely() {
        let mut n = Value::from_scalar(ScalarSnapshot::Number(7), 0);
        assert!(eval_leader(b'-', &mut n));
        assert_eq!(n.scalar_snapshot(), Some(ScalarSnapshot::Number(-7)));
        assert!(eval_leader(b'+', &mut n));
        assert_eq!(n.scalar_snapshot(), Some(ScalarSnapshot::Number(-7)));
        assert!(eval_leader(b'!', &mut n));
        assert_eq!(n.scalar_snapshot(), Some(ScalarSnapshot::Number(0)));
        assert!(eval_leader(b'!', &mut n));
        assert_eq!(n.scalar_snapshot(), Some(ScalarSnapshot::Number(1)));

        let mut f = Value::from_scalar(ScalarSnapshot::Float(2.5), 0);
        assert!(eval_leader(b'-', &mut f));
        assert_eq!(f.scalar_snapshot(), Some(ScalarSnapshot::Float(-2.5)));
        assert!(eval_leader(b'!', &mut f));
        assert_eq!(f.scalar_snapshot(), Some(ScalarSnapshot::Number(0)));
    }

    #[test]
    fn slot_let_targets_always_require_capital_funcref_name() {
        let mut env = CompileEnv::new(Vec::new());
        for line in [b"x = 1".as_slice(), b"l:foo_1 = 2", b"_bar = 3"] {
            let let_ = parse_let(line, &mut env).expect("slot let");
            assert!(let_.slot.is_some());
            let name_bytes = let_.name.strip_suffix(&[0]).unwrap_or(&let_.name);
            assert!(requires_capital_funcref_name(name_bytes));
        }
        assert!(parse_let(b"Foo = 1", &mut env).is_none());
        assert!(parse_let(b"l:Foo = 1", &mut env).is_none());
    }
}
