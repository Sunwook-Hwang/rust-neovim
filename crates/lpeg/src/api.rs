//! The raw library functions behind the `lpeg` table.
//!
//! Each function returns its results normally, or the error sentinel
//! followed by the error value and a level, which the Lua glue turns into
//! a Lua error (see the crate docs). Argument checks follow the Lua
//! auxiliary library conventions (`luaL_checkinteger`, `luaL_checklstring`,
//! `luaL_argerror`), because LPeg is a C library built on them and its
//! error messages come from there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mlua::{AnyUserData, Lua, MultiValue, Table, UserData, Value};
use mlua_sys as ffi;

use super::capture::Eval;
use super::compile::{self, Program};
use super::constant::Constant;
use super::tree::{self, Cap, CharSet, Grammar, GrammarErr, MAX_BEHIND, MAX_RULES, Node, P, Rule};
use super::vm::{self, MatchInput};
use super::{LpErr, State, rule_name};

/// Largest value accepted by `lpeg.setmaxstack`.
const MAX_STACK_LIMIT: i64 = 21_474_836;

/// Largest index of `lpeg.Carg` and of numbered captures.
const MAX_INDEX: i64 = 32767;

/// Number of values above which a match reports a Lua stack overflow.
/// Kept below mlua's ~7,996 auxiliary stack slot limit so LuaJIT never panics.
pub(crate) const MAX_RESULTS: usize = 7_500;

/// A pattern userdata.
pub(crate) struct Pattern {
    pub tree: P,
    prog: RefCell<Option<Rc<Program>>>,
}

impl Pattern {
    fn new(tree: P) -> Pattern {
        Pattern {
            tree,
            prog: RefCell::new(None),
        }
    }
}

pub(super) const METATABLE: &std::ffi::CStr = c"lpeg-pattern";

impl UserData for Pattern {}

/// The outer userdata owns a Lua environment. Lua can collect cycles between
/// patterns and their capture values, and owns the inner Rust userdata's lifetime.
fn create_pattern(lua: &Lua, tree: P) -> mlua::Result<AnyUserData> {
    let environment = lua.create_table()?;
    tree::root_constants(&tree, &environment)?;
    environment.raw_set(super::sentinel(), lua.create_userdata(Pattern::new(tree))?)?;
    // The environment is at stack index 1. Leave only the new userdata.
    unsafe {
        lua.exec_raw(environment, |state| {
            ffi::lua_newuserdata(state, 0);
            ffi::luaL_getmetatable(state, METATABLE.as_ptr());
            ffi::lua_setmetatable(state, -2);
            ffi::lua_pushvalue(state, 1);
            ffi::lua_setfenv(state, -2);
            ffi::lua_remove(state, 1);
        })
    }
}

fn pattern_storage(lua: &Lua, value: &Value) -> mlua::Result<Option<AnyUserData>> {
    let Value::UserData(userdata) = value else {
        return Ok(None);
    };
    // Check the public metatable before reading the Lua environment.
    let environment: Option<Table> = unsafe {
        lua.exec_raw(userdata.clone(), |state| {
            if ffi::lua_getmetatable(state, 1) == 0 {
                ffi::lua_settop(state, 0);
                return;
            }
            ffi::luaL_getmetatable(state, METATABLE.as_ptr());
            let is_pattern = ffi::lua_rawequal(state, -1, -2) != 0;
            ffi::lua_settop(state, 1);
            if is_pattern {
                ffi::lua_getfenv(state, 1);
            }
            ffi::lua_remove(state, 1);
        })
    }?;
    match environment {
        Some(environment) => environment.raw_get(super::sentinel()),
        None => Ok(None),
    }
}

type RawFn = fn(&Lua, &State, MultiValue) -> Result<MultiValue, LpErr>;

/// The raw functions, by name.
pub(crate) fn functions() -> Vec<(&'static str, RawFn)> {
    vec![
        ("P", lp_p),
        ("R", lp_r),
        ("S", lp_s),
        ("utfR", lp_utf_range),
        ("V", lp_v),
        ("B", lp_b),
        ("C", |l, s, a| simple_capture(l, s, a, Cap::Simple)),
        ("Ct", |l, s, a| simple_capture(l, s, a, Cap::Table)),
        ("Cs", |l, s, a| simple_capture(l, s, a, Cap::Subst)),
        ("Carg", lp_carg),
        ("Cb", lp_cb),
        ("Cc", lp_cc),
        ("Cf", |l, s, a| func_capture(l, s, a, true)),
        ("Cmt", |l, s, a| func_capture(l, s, a, false)),
        ("Cg", lp_cg),
        ("Cp", |l, _, _| {
            new_pattern(
                l,
                Rc::new(Node::Capture(Cap::Position, Rc::new(Node::True))),
            )
        }),
        ("match", lp_match),
        ("type", lp_type),
        ("setmaxstack", lp_setmaxstack),
        ("locale", lp_locale),
        ("pcode", lp_pcode),
        ("ptree", lp_ptree),
        ("__gc", lp_gc),
        ("__add", |l, s, a| binop(l, s, a, tree::choice)),
        ("__sub", |l, s, a| binop(l, s, a, tree::diff)),
        ("__mul", |l, s, a| binop(l, s, a, tree::seq)),
        ("__div", lp_div),
        ("__mod", |l, s, a| {
            let pattern = to_tree(l, s, a.front(), 1)?;
            let function = a.get(1).cloned().unwrap_or(Value::Nil);
            new_pattern(
                l,
                Rc::new(Node::Capture(
                    Cap::Accumulator(Constant::new(&s.constants, &function)?),
                    pattern,
                )),
            )
        }),
        ("__pow", lp_pow),
        ("__unm", |l, s, a| {
            let p = to_tree(l, s, a.front(), 1)?;
            new_pattern(l, Rc::new(Node::Not(p)))
        }),
        ("__len", |l, s, a| {
            let p = to_tree(l, s, a.front(), 1)?;
            new_pattern(l, Rc::new(Node::And(p)))
        }),
    ]
}

fn one(v: Value) -> Result<MultiValue, LpErr> {
    let mut m = MultiValue::new();
    m.push_back(v);
    Ok(m)
}

fn new_pattern(lua: &Lua, tree: P) -> Result<MultiValue, LpErr> {
    if tree::constant_count(&tree) > usize::from(u16::MAX) {
        return Err(LpErr::Msg("too many Lua values in pattern".into()));
    }
    let ud = create_pattern(lua, tree)?;
    one(Value::UserData(ud))
}

/// The type name used by `luaL_typeerror`.
fn arg_type_name(v: Option<&Value>) -> String {
    match v {
        None => "no value".into(),
        Some(v) => super::type_name(v).into(),
    }
}

fn type_error(_lua: &Lua, _st: &State, v: Option<&Value>, n: u32, expected: &str) -> LpErr {
    LpErr::Arg(n, format!("{expected} expected, got {}", arg_type_name(v)))
}

fn pattern_of(lua: &Lua, value: &Value) -> Result<Option<P>, LpErr> {
    if let Some(storage) = pattern_storage(lua, value)? {
        return Ok(Some(storage.borrow::<Pattern>()?.tree.clone()));
    }
    Ok(None)
}

fn lp_gc(lua: &Lua, st: &State, args: MultiValue) -> Result<MultiValue, LpErr> {
    let storage = match args.front() {
        Some(value) => pattern_storage(lua, value)?,
        None => None,
    };
    let storage = storage.ok_or_else(|| type_error(lua, st, args.front(), 1, "lpeg-pattern"))?;
    storage.borrow::<Pattern>()?.prog.replace(None);
    Ok(MultiValue::new())
}

pub(super) fn lua_integer(number: f64) -> i64 {
    // LuaJIT truncates finite numbers and returns INT64_MIN on conversion overflow.
    const MIN: f64 = i64::MIN as f64;
    if (MIN..-MIN).contains(&number) {
        number as i64
    } else {
        i64::MIN
    }
}

/// `luaL_checkinteger`.
fn check_integer(lua: &Lua, st: &State, v: Option<&Value>, n: u32) -> Result<i64, LpErr> {
    if let Some(v) = v {
        if let Value::Integer(i) = v {
            return Ok(*i);
        }
        if let Some(number) = lua.coerce_number(v.clone())? {
            return Ok(lua_integer(number));
        }
    }
    Err(type_error(lua, st, v, n, "number"))
}

/// `luaL_checklstring`.
fn check_string(lua: &Lua, st: &State, v: Option<&Value>, n: u32) -> Result<mlua::String, LpErr> {
    match v {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(v @ (Value::Integer(_) | Value::Number(_))) => match lua.coerce_string(v.clone())? {
            Some(s) => Ok(s),
            None => Err(type_error(lua, st, Some(v), n, "string")),
        },
        v => Err(type_error(lua, st, v, n, "string")),
    }
}

/// Converts a value to a pattern tree (`getpatt` in the manual's terms).
pub(crate) fn to_tree(lua: &Lua, st: &State, v: Option<&Value>, n: u32) -> Result<P, LpErr> {
    let Some(v) = v else {
        return Err(type_error(lua, st, None, n, "lpeg-pattern"));
    };
    Ok(match v {
        Value::UserData(_) => {
            pattern_of(lua, v)?.ok_or_else(|| type_error(lua, st, Some(v), n, "lpeg-pattern"))?
        }
        Value::String(s) => tree::literal(&s.as_bytes()),
        Value::Integer(_) | Value::Number(_) => {
            let i = check_integer(lua, st, Some(v), n)?;
            // LPeg converts the count to a C int.
            tree::any_n(i as i32 as i64)
        }
        Value::Boolean(true) => Rc::new(Node::True),
        Value::Boolean(false) => Rc::new(Node::False),
        Value::Table(t) => grammar(lua, st, t, n)?,
        Value::Function(_) => Rc::new(Node::Capture(
            Cap::RunTime(Constant::new(&st.constants, v)?),
            Rc::new(Node::True),
        )),
        _ => return Err(type_error(lua, st, Some(v), n, "lpeg-pattern")),
    })
}

/// Builds a grammar from a table.
fn grammar(lua: &Lua, st: &State, t: &Table, argn: u32) -> Result<P, LpErr> {
    // A string or number at index 1 names the initial rule; anything
    // else means that index 1 is the initial rule itself.
    let first: Value = t.raw_get(1)?;
    let named = matches!(
        first,
        Value::String(_) | Value::Integer(_) | Value::Number(_)
    );
    let init_key = if named {
        first.clone()
    } else {
        Value::Integer(1)
    };
    let init = if named {
        st.index(Value::Table(t.clone()), init_key.clone())?
    } else {
        first
    };
    if init.is_nil() {
        return Err(LpErr::Msg("grammar has no initial rule".into()));
    }
    let Some(body) = pattern_of(lua, &init)? else {
        return Err(LpErr::Msg(format!(
            "initial rule '{}' is not a pattern",
            rule_name(lua, &init_key)
        )));
    };
    let mut keys = vec![init_key.clone()];
    let mut bodies = vec![body];
    for pair in t.pairs::<Value, Value>() {
        let (k, v) = pair?;
        if tree::key_eq(&k, &init_key) || lua.coerce_number(k.clone())? == Some(1.0) {
            continue;
        }
        let Some(body) = pattern_of(lua, &v)? else {
            return Err(LpErr::Msg(format!(
                "rule '{}' is not a pattern",
                rule_name(lua, &k)
            )));
        };
        keys.push(k);
        bodies.push(body);
        if keys.len() > MAX_RULES {
            return Err(LpErr::Arg(argn, "grammar has too many rules".into()));
        }
    }
    let err = |e: GrammarErr, keys: &[Value]| match e {
        GrammarErr::Undefined(k) => LpErr::Msg(format!(
            "rule '{}' undefined in given grammar",
            rule_name(lua, &k)
        )),
        GrammarErr::LeftRec(i) => LpErr::Msg(format!(
            "rule '{}' may be left recursive",
            rule_name(lua, &keys[i as usize])
        )),
        GrammarErr::EmptyLoop(i) => LpErr::Msg(format!(
            "empty loop in rule '{}'",
            rule_name(lua, &keys[i as usize])
        )),
        GrammarErr::Other(e) => e,
    };
    let mut memo = HashMap::new();
    let mut rules = Vec::with_capacity(keys.len());
    for body in &bodies {
        let body = tree::resolve(body, &keys, &mut memo, 0).map_err(|e| err(e, &keys))?;
        rules.push(Rule { body });
    }
    let nullable = tree::rules_nullable(&rules)?;
    let keys_in_lua = keys
        .iter()
        .map(|key| Constant::new(&st.constants, key))
        .collect::<mlua::Result<_>>()?;
    let g = Grammar {
        rules,
        nullable,
        keys: keys_in_lua,
    };
    tree::check_left_recursion(&g).map_err(|e| err(e, &keys))?;
    tree::check_loops(&g).map_err(|e| err(e, &keys))?;
    Ok(Rc::new(Node::Grammar(Rc::new(g))))
}

fn lp_p(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    if a.is_empty() {
        return Err(LpErr::Arg(1, "value expected".into()));
    }
    if let Some(v @ Value::UserData(_)) = a.front()
        && pattern_storage(lua, v)?.is_some()
    {
        return one(v.clone());
    }
    let t = to_tree(lua, st, a.front(), 1)?;
    new_pattern(lua, t)
}

fn lp_r(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let mut set = CharSet::EMPTY;
    for (i, v) in a.iter().enumerate() {
        let s = check_string(lua, st, Some(v), i as u32 + 1)?;
        let b = s.as_bytes();
        if b.len() != 2 {
            return Err(LpErr::Arg(
                i as u32 + 1,
                "range must have two characters".into(),
            ));
        }
        if b[0] <= b[1] {
            set = set.union(&CharSet::range(b[0], b[1]));
        }
    }
    new_pattern(lua, tree::set_node(set))
}

fn lp_s(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let s = check_string(lua, st, a.front(), 1)?;
    let mut set = CharSet::EMPTY;
    for &c in s.as_bytes().iter() {
        set.insert(c);
    }
    new_pattern(lua, tree::set_node(set))
}

fn lp_v(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let key = match a.front() {
        Some(Value::Nil) => return Err(LpErr::Arg(1, "non-nil value expected".into())),
        Some(v) => v.clone(),
        // The original constructor uses its newly pushed pattern as the key
        // when called without any arguments.
        None => Value::LightUserData(mlua::LightUserData(std::ptr::null_mut())),
    };
    new_pattern(
        lua,
        Rc::new(Node::Open(Constant::new(&st.constants, &key)?)),
    )
}

fn lp_b(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    let Some(n) = tree::fixed_len(&p, None, &mut Vec::new(), 0)? else {
        return Err(LpErr::Arg(1, "pattern may not have fixed length".into()));
    };
    if tree::has_captures(&p, None, &mut Vec::new(), 0)? {
        return Err(LpErr::Arg(1, "pattern have captures".into()));
    }
    if n > MAX_BEHIND {
        return Err(LpErr::Arg(1, "pattern too long to look behind".into()));
    }
    new_pattern(lua, Rc::new(Node::Behind(p, n)))
}

fn simple_capture(lua: &Lua, st: &State, a: MultiValue, cap: Cap) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    new_pattern(lua, Rc::new(Node::Capture(cap, p)))
}

fn func_capture(lua: &Lua, st: &State, a: MultiValue, fold: bool) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    let f = match a.get(1) {
        Some(f @ Value::Function(_)) => Constant::new(&st.constants, f)?,
        v => return Err(type_error(lua, st, v, 2, "function")),
    };
    let cap = if fold { Cap::Fold(f) } else { Cap::RunTime(f) };
    new_pattern(lua, Rc::new(Node::Capture(cap, p)))
}

fn lp_carg(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let n = check_integer(lua, st, a.front(), 1)? as i32 as i64;
    if !(1..=MAX_INDEX).contains(&n) {
        return Err(LpErr::Arg(1, "invalid argument index".into()));
    }
    new_pattern(
        lua,
        Rc::new(Node::Capture(Cap::Arg(n as u32), Rc::new(Node::True))),
    )
}

fn lp_cb(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let Some(k) = a.front() else {
        return Err(LpErr::Arg(1, "value expected".into()));
    };
    new_pattern(
        lua,
        Rc::new(Node::Capture(
            Cap::Back(Constant::new(&st.constants, k)?),
            Rc::new(Node::True),
        )),
    )
}

fn lp_cc(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    if a.is_empty() {
        return new_pattern(lua, Rc::new(Node::True));
    }
    let vals = a
        .iter()
        .map(|value| Constant::new(&st.constants, value))
        .collect::<mlua::Result<Rc<[_]>>>()?;
    new_pattern(
        lua,
        Rc::new(Node::Capture(Cap::Const(vals), Rc::new(Node::True))),
    )
}

fn lp_cg(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    let key = match a.get(1) {
        None | Some(Value::Nil) => None,
        Some(v) => Some(Constant::new(&st.constants, v)?),
    };
    new_pattern(lua, Rc::new(Node::Capture(Cap::Group(key), p)))
}

fn binop(lua: &Lua, st: &State, a: MultiValue, f: fn(P, P) -> P) -> Result<MultiValue, LpErr> {
    let x = to_tree(lua, st, a.front(), 1)?;
    let y = to_tree(lua, st, a.get(1), 2)?;
    new_pattern(lua, f(x, y))
}

fn lp_pow(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    let n = check_integer(lua, st, a.get(1), 2)?;
    new_pattern(lua, tree::repeat(p, n)?)
}

fn lp_utf_range(lua: &Lua, st: &State, args: MultiValue) -> Result<MultiValue, LpErr> {
    let lo = check_integer(lua, st, args.front(), 1)? as u64;
    let hi = check_integer(lua, st, args.get(1), 2)? as u64;
    if lo > hi {
        return Err(LpErr::Arg(2, "empty range".into()));
    }
    if hi > 0x10ffff {
        return Err(LpErr::Arg(
            if lo > 0x10ffff { 1 } else { 2 },
            "invalid code point".into(),
        ));
    }
    if hi <= 0x7f {
        return new_pattern(lua, tree::set_node(CharSet::range(lo as u8, hi as u8)));
    }
    new_pattern(lua, Rc::new(Node::UtfRange(lo as u32, hi as u32)))
}

fn lp_div(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let p = to_tree(lua, st, a.front(), 1)?;
    let v = a.get(1).cloned().unwrap_or(Value::Nil);
    let cap = match &v {
        Value::Integer(_) | Value::Number(_) => {
            let n = check_integer(lua, st, Some(&v), 2)? as i32 as i64;
            if !(0..=MAX_INDEX).contains(&n) {
                return Err(LpErr::Arg(1, "invalid number".into()));
            }
            Cap::Num(n as u32)
        }
        Value::String(s) => Cap::Str(s.as_bytes().to_vec().into()),
        Value::Table(_) => Cap::Query(Constant::new(&st.constants, &v)?),
        Value::Function(_) => Cap::Func(Constant::new(&st.constants, &v)?),
        _ => {
            let kind = a.get(1).map_or("no value", super::type_name);
            return Err(LpErr::Msg(format!(
                "unexpected {kind} as 2nd operand to LPeg '/'"
            )));
        }
    };
    new_pattern(lua, Rc::new(Node::Capture(cap, p)))
}

fn lp_type(lua: &Lua, _st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    match a.front() {
        Some(value) if pattern_storage(lua, value)?.is_some() => {
            one(Value::String(lua.create_string("pattern")?))
        }
        _ => one(Value::Nil),
    }
}

fn lp_setmaxstack(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let n = check_integer(lua, st, a.front(), 1)?;
    if !(1..=MAX_STACK_LIMIT).contains(&n) {
        return Err(LpErr::Arg(1, "out of range".into()));
    }
    st.max_stack.set(n as usize);
    Ok(MultiValue::new())
}

fn lp_locale(lua: &Lua, st: &State, a: MultiValue) -> Result<MultiValue, LpErr> {
    let t = match a.front() {
        None | Some(Value::Nil) => lua.create_table()?,
        Some(Value::Table(t)) => t.clone(),
        v => return Err(type_error(lua, st, v, 1, "table")),
    };
    type Predicate = unsafe extern "C" fn(libc::c_int) -> libc::c_int;
    let classes: [(&str, Predicate); 11] = [
        ("alnum", libc::isalnum),
        ("alpha", libc::isalpha),
        ("cntrl", libc::iscntrl),
        ("digit", libc::isdigit),
        ("graph", libc::isgraph),
        ("lower", libc::islower),
        ("print", libc::isprint),
        ("punct", libc::ispunct),
        ("space", libc::isspace),
        ("upper", libc::isupper),
        ("xdigit", libc::isxdigit),
    ];
    for (name, predicate) in classes {
        let mut charset = CharSet::EMPTY;
        for byte in 0..=u8::MAX {
            // The C locale predicates accept each unsigned byte.
            if unsafe { predicate(i32::from(byte)) } != 0 {
                charset.insert(byte);
            }
        }
        t.set(name, create_pattern(lua, tree::set_node(charset))?)?;
    }
    one(Value::Table(t))
}

/// The compiled program of a pattern argument, cached in the userdata.
fn program(lua: &Lua, st: &State, v: Option<&Value>) -> Result<Rc<Program>, LpErr> {
    if let Some(value) = v
        && let Some(storage) = pattern_storage(lua, value)?
    {
        let p = storage.borrow::<Pattern>()?;
        if let Some(prog) = p.prog.borrow().as_ref() {
            return Ok(prog.clone());
        }
        let prog = Rc::new(compile::compile(lua, &p.tree)?);
        *p.prog.borrow_mut() = Some(prog.clone());
        return Ok(prog);
    }
    let t = to_tree(lua, st, v, 1)?;
    Ok(Rc::new(compile::compile(lua, &t)?))
}

fn lp_match(lua: &Lua, st: &State, args: MultiValue) -> Result<MultiValue, LpErr> {
    let prog = program(lua, st, args.front())?;
    let subject = check_string(lua, st, args.get(1), 2)?;
    let init = match args.get(2) {
        None | Some(Value::Nil) => 1,
        v => check_integer(lua, st, v, 3)?,
    };
    let extra: Vec<Value> = args.iter().skip(3).cloned().collect();
    let mut a = MultiValue::new();
    let bytes = subject.as_bytes();
    let len = bytes.len();
    let start = if init > 0 {
        ((init - 1) as u64).min(len as u64) as usize
    } else if init.unsigned_abs() <= len as u64 {
        len - init.unsigned_abs() as usize
    } else {
        0
    };
    let mut buf = st.pool.borrow_mut().pop().unwrap_or_default();
    let inp = MatchInput {
        lua,
        st,
        subject: &subject,
        bytes: &bytes,
        args: &extra,
        max_stack: st.max_stack.get(),
    };
    let result = match vm::run(&prog, &inp, start, &mut buf) {
        Ok(Some(end)) => {
            if buf.caps.is_empty() {
                a.push_back(Value::Integer(end as i64 + 1));
                Ok(a)
            } else {
                let mut ev = Eval::new(lua, st, &buf.caps, &bytes, &prog, &buf.dynvals, &extra);
                ev.out = std::mem::take(&mut buf.out);
                let r = match ev.eval_range(0, buf.caps.len()) {
                    Ok(()) if ev.out.is_empty() => {
                        a.push_back(Value::Integer(end as i64 + 1));
                        Ok(a)
                    }
                    Ok(()) if ev.out.len() > MAX_RESULTS => Err(LpErr::Raw(Value::String(
                        lua.create_string("stack overflow (too many captures)")?,
                    ))),
                    Ok(()) => {
                        a.extend(ev.out.drain(..));
                        Ok(a)
                    }
                    Err(e) => Err(e),
                };
                ev.out.clear();
                buf.out = ev.out;
                r
            }
        }
        Ok(None) => {
            a.push_back(Value::Nil);
            Ok(a)
        }
        Err(e) => Err(e),
    };
    buf.reset();
    st.pool.borrow_mut().push(buf);
    result
}

fn lp_ptree(lua: &Lua, st: &State, args: MultiValue) -> Result<MultiValue, LpErr> {
    let tree = to_tree(lua, st, args.front(), 1)?;
    if !matches!(args.get(1), None | Some(Value::Nil | Value::Boolean(false))) {
        compile::compile(lua, &tree)?;
    }
    Err(LpErr::Msg("function only implemented in debug mode".into()))
}

fn lp_pcode(lua: &Lua, st: &State, args: MultiValue) -> Result<MultiValue, LpErr> {
    let Some(value) = args.front() else {
        return Err(type_error(lua, st, None, 1, "lpeg-pattern"));
    };
    if pattern_storage(lua, value)?.is_none() {
        return Err(type_error(lua, st, Some(value), 1, "lpeg-pattern"));
    }
    Err(LpErr::Msg("function only implemented in debug mode".into()))
}
