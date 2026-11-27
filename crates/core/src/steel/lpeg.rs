//! Pure-Rust LPeg 1.1.0 compatible PEG engine for Steel (`BuiltInModule "rvim/lpeg"`).
//!
//! Zero `unsafe`, zero LuaJIT dependency. Exposes all 20 `vim.lpeg` APIs plus
//! pattern combinators (`lpeg/seq`, `lpeg/choice`, `lpeg/diff`, `lpeg/not`,
//! `lpeg/and`, `lpeg/rep`, `lpeg/div`) used by Steel callers and `rvim/re`.

#![allow(dead_code)]

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{Custom, FromSteelVal, IntoSteelVal, SteelHashMap, SteelString};
use steel::steel_vm::VmCore;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

thread_local! {
    static MAX_STACK: Cell<usize> = const { Cell::new(400) };
}

fn err_generic(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, msg.into())
}

fn err_type(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

fn err_arity(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::ArityMismatch, msg.into())
}

#[derive(Clone)]
enum RuleKey {
    Int(isize),
    Str(String),
}

impl RuleKey {
    fn from_steel(v: &SteelVal) -> Result<Self, SteelErr> {
        match v {
            SteelVal::IntV(n) => Ok(Self::Int(*n)),
            SteelVal::StringV(s) => Ok(Self::Str(s.to_string())),
            _ => Err(err_type("lpeg: rule key must be an integer or string")),
        }
    }

    fn as_key(&self) -> String {
        match self {
            Self::Int(n) => format!("#i:{n}"),
            Self::Str(s) => format!("#s:{s}"),
        }
    }
}

#[derive(Clone)]
enum DivTarget {
    Func(SteelVal),
    Str(String),
    Table(SteelHashMap),
    Num(usize),
}

#[derive(Clone)]
enum PatNode {
    True,
    False,
    Literal(Vec<u8>),
    Any(usize),
    Set([bool; 256]),
    Seq(Vec<Rc<PatNode>>),
    Choice(Vec<Rc<PatNode>>),
    /// `Rep(p, min)` for `>= min` repetitions; `AtMost(p, max)` for `<= max`.
    RepMin(Rc<PatNode>, usize),
    RepMax(Rc<PatNode>, usize),
    Not(Rc<PatNode>),
    And(Rc<PatNode>),
    Diff(Rc<PatNode>, Rc<PatNode>),
    Behind(Rc<PatNode>, usize),
    Var(RuleKey),
    Grammar {
        entry: String,
        rules: HashMap<String, Rc<PatNode>>,
    },
    // Captures
    CapSimple(Rc<PatNode>),
    CapPos,
    CapConst(Vec<SteelVal>),
    CapArg(usize),
    CapBack(String),
    CapGroup(Rc<PatNode>, Option<String>),
    CapTable(Rc<PatNode>),
    CapSubst(Rc<PatNode>),
    CapFold(Rc<PatNode>, SteelVal),
    CapDiv(Rc<PatNode>, DivTarget),
    CapMatchTime(Rc<PatNode>, SteelVal),
}

#[derive(Clone)]
pub(crate) struct LpegPattern(Rc<PatNode>);

impl Custom for LpegPattern {}

impl LpegPattern {
    fn new(node: PatNode) -> Self {
        Self(Rc::new(node))
    }

    fn into_val(self) -> Result<SteelVal, SteelErr> {
        self.into_steelval()
    }
}

fn is_callable(v: &SteelVal) -> bool {
    matches!(
        v,
        SteelVal::Closure(_)
            | SteelVal::FuncV(_)
            | SteelVal::MutFunc(_)
            | SteelVal::BuiltIn(_)
            | SteelVal::BoxedFunction(_)
    )
}

fn to_pattern(v: &SteelVal) -> Result<Rc<PatNode>, SteelErr> {
    if let Ok(p) = LpegPattern::from_steelval(v) {
        return Ok(p.0);
    }
    match v {
        SteelVal::StringV(s) => {
            if s.is_empty() {
                Ok(Rc::new(PatNode::True))
            } else {
                Ok(Rc::new(PatNode::Literal(s.as_bytes().to_vec())))
            }
        }
        SteelVal::IntV(n) => {
            if *n == 0 {
                Ok(Rc::new(PatNode::True))
            } else if *n > 0 {
                Ok(Rc::new(PatNode::Any(*n as usize)))
            } else {
                Ok(Rc::new(PatNode::Not(Rc::new(PatNode::Any(
                    n.unsigned_abs(),
                )))))
            }
        }
        SteelVal::BoolV(b) => Ok(Rc::new(if *b { PatNode::True } else { PatNode::False })),
        SteelVal::HashMapV(map) => build_grammar_from_hash(map),
        SteelVal::ListV(list) => {
            let items: Vec<SteelVal> = list.iter().cloned().collect();
            build_grammar_from_slice(&items)
        }
        SteelVal::VectorV(vec) => {
            let items: Vec<SteelVal> = vec.iter().cloned().collect();
            build_grammar_from_slice(&items)
        }
        _ if is_callable(v) => Ok(Rc::new(PatNode::CapMatchTime(
            Rc::new(PatNode::True),
            v.clone(),
        ))),
        _ => Err(err_type(format!(
            "lpeg.P: cannot convert value of this type to pattern: {v}"
        ))),
    }
}

fn build_grammar_from_slice(items: &[SteelVal]) -> Result<Rc<PatNode>, SteelErr> {
    if items.is_empty() {
        return Err(err_generic("lpeg.P: empty grammar"));
    }
    let mut rules = HashMap::new();
    for (idx, item) in items.iter().enumerate() {
        let key = RuleKey::Int((idx + 1) as isize).as_key();
        rules.insert(key, to_pattern(item)?);
    }
    Ok(Rc::new(PatNode::Grammar {
        entry: RuleKey::Int(1).as_key(),
        rules,
    }))
}

fn build_grammar_from_hash(map: &SteelHashMap) -> Result<Rc<PatNode>, SteelErr> {
    let mut rules = HashMap::new();
    let mut entry_rule: Option<String> = None;

    for (k, v) in map.iter() {
        let rk = RuleKey::from_steel(k)?;
        let is_entry = matches!(rk, RuleKey::Int(1)) || matches!(&rk, RuleKey::Str(s) if s == "1");
        if is_entry {
            if let SteelVal::StringV(target) = v {
                entry_rule = Some(RuleKey::Str(target.to_string()).as_key());
                continue;
            } else if let SteelVal::IntV(target) = v {
                entry_rule = Some(RuleKey::Int(*target).as_key());
                continue;
            } else {
                let pat = to_pattern(v)?;
                let key = RuleKey::Int(1).as_key();
                rules.insert(key.clone(), pat);
                entry_rule = Some(key);
                continue;
            }
        }
        rules.insert(rk.as_key(), to_pattern(v)?);
    }

    let entry = entry_rule.ok_or_else(|| {
        err_generic("lpeg.P: grammar table must have an initial rule at key 1 or \"1\"")
    })?;
    if !rules.contains_key(&entry) {
        return Err(err_generic("lpeg.P: initial rule not found in grammar"));
    }
    Ok(Rc::new(PatNode::Grammar { entry, rules }))
}

fn fixed_len(
    node: &PatNode,
    grammar: Option<&HashMap<String, Rc<PatNode>>>,
    depth: usize,
) -> Option<usize> {
    if depth > 64 {
        return None;
    }
    match node {
        PatNode::True | PatNode::Not(_) | PatNode::And(_) | PatNode::Behind(_, _) => Some(0),
        PatNode::False => None,
        PatNode::Literal(bytes) => Some(bytes.len()),
        PatNode::Any(n) => Some(*n),
        PatNode::Set(_) => Some(1),
        PatNode::Seq(parts) => {
            let mut sum = 0usize;
            for p in parts {
                sum = sum.checked_add(fixed_len(p, grammar, depth + 1)?)?;
            }
            Some(sum)
        }
        PatNode::Choice(alts) => {
            let first = fixed_len(alts.first()?, grammar, depth + 1)?;
            for a in &alts[1..] {
                if fixed_len(a, grammar, depth + 1)? != first {
                    return None;
                }
            }
            Some(first)
        }
        PatNode::Diff(a, _) => fixed_len(a, grammar, depth + 1),
        PatNode::Var(k) => {
            let rules = grammar?;
            let target = rules.get(&k.as_key())?;
            fixed_len(target, grammar, depth + 1)
        }
        PatNode::Grammar { entry, rules } => {
            let target = rules.get(entry)?;
            fixed_len(target, Some(rules), depth + 1)
        }
        _ => None,
    }
}

fn has_captures(node: &PatNode) -> bool {
    match node {
        PatNode::CapSimple(_)
        | PatNode::CapPos
        | PatNode::CapConst(_)
        | PatNode::CapArg(_)
        | PatNode::CapBack(_)
        | PatNode::CapGroup(_, _)
        | PatNode::CapTable(_)
        | PatNode::CapSubst(_)
        | PatNode::CapFold(_, _)
        | PatNode::CapDiv(_, _)
        | PatNode::CapMatchTime(_, _) => true,
        PatNode::Seq(v) | PatNode::Choice(v) => v.iter().any(|p| has_captures(p)),
        PatNode::RepMin(p, _)
        | PatNode::RepMax(p, _)
        | PatNode::Not(p)
        | PatNode::And(p)
        | PatNode::Behind(p, _) => has_captures(p),
        PatNode::Diff(a, b) => has_captures(a) || has_captures(b),
        PatNode::Grammar { rules, .. } => rules.values().any(|p| has_captures(p)),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Capture values & Match Engine
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct CapEntry {
    start: usize,
    end: usize,
    name: Option<String>,
    values: Vec<SteelVal>,
}

struct MatchCtx<'a> {
    subject: &'a [u8],
    subject_str: &'a str,
    extra_args: &'a [SteelVal],
    max_stack: usize,
    depth: usize,
    grammars: Vec<&'a HashMap<String, Rc<PatNode>>>,
}

impl<'a> MatchCtx<'a> {
    fn match_node(
        &mut self,
        node: &'a PatNode,
        pos: usize,
        caps: &mut Vec<CapEntry>,
    ) -> Result<Option<usize>, SteelErr> {
        self.depth += 1;
        if self.depth > self.max_stack {
            self.depth -= 1;
            return Err(err_generic("too many pending calls/choices"));
        }
        let res = self.match_node_inner(node, pos, caps);
        self.depth -= 1;
        res
    }

    fn match_node_inner(
        &mut self,
        node: &'a PatNode,
        pos: usize,
        caps: &mut Vec<CapEntry>,
    ) -> Result<Option<usize>, SteelErr> {
        match node {
            PatNode::True => Ok(Some(pos)),
            PatNode::False => Ok(None),
            PatNode::Literal(lit) => {
                if self.subject.get(pos..pos + lit.len()) == Some(lit.as_slice()) {
                    Ok(Some(pos + lit.len()))
                } else {
                    Ok(None)
                }
            }
            PatNode::Any(n) => {
                if pos + n <= self.subject.len() {
                    Ok(Some(pos + n))
                } else {
                    Ok(None)
                }
            }
            PatNode::Set(table) => {
                if let Some(&b) = self.subject.get(pos)
                    && table[b as usize]
                {
                    return Ok(Some(pos + 1));
                }
                Ok(None)
            }
            PatNode::Seq(parts) => {
                let cap_mark = caps.len();
                let mut cur = pos;
                for p in parts {
                    match self.match_node(p, cur, caps)? {
                        Some(next) => cur = next,
                        None => {
                            caps.truncate(cap_mark);
                            return Ok(None);
                        }
                    }
                }
                Ok(Some(cur))
            }
            PatNode::Choice(alts) => {
                let cap_mark = caps.len();
                for a in alts {
                    if let Some(next) = self.match_node(a, pos, caps)? {
                        return Ok(Some(next));
                    }
                    caps.truncate(cap_mark);
                }
                Ok(None)
            }
            PatNode::RepMin(p, min) => {
                let cap_mark = caps.len();
                let mut cur = pos;
                let mut count = 0usize;
                loop {
                    let step_cap = caps.len();
                    match self.match_node(p, cur, caps)? {
                        Some(next) => {
                            count += 1;
                            if next == cur && count >= *min {
                                // Prevent infinite loop on empty match once min is satisfied
                                break;
                            }
                            if next == cur && count > self.max_stack {
                                caps.truncate(cap_mark);
                                return Err(err_generic("loop body may accept empty string"));
                            }
                            cur = next;
                        }
                        None => {
                            caps.truncate(step_cap);
                            break;
                        }
                    }
                }
                if count >= *min {
                    Ok(Some(cur))
                } else {
                    caps.truncate(cap_mark);
                    Ok(None)
                }
            }
            PatNode::RepMax(p, max) => {
                let mut cur = pos;
                for _ in 0..*max {
                    let step_cap = caps.len();
                    match self.match_node(p, cur, caps)? {
                        Some(next) => cur = next,
                        None => {
                            caps.truncate(step_cap);
                            break;
                        }
                    }
                }
                Ok(Some(cur))
            }
            PatNode::Not(p) => {
                let mut scratch = Vec::new();
                match self.match_node(p, pos, &mut scratch)? {
                    Some(_) => Ok(None),
                    None => Ok(Some(pos)),
                }
            }
            PatNode::And(p) => {
                let mut scratch = Vec::new();
                match self.match_node(p, pos, &mut scratch)? {
                    Some(_) => Ok(Some(pos)),
                    None => Ok(None),
                }
            }
            PatNode::Diff(a, b) => {
                let mut scratch = Vec::new();
                if self.match_node(b, pos, &mut scratch)?.is_some() {
                    return Ok(None);
                }
                self.match_node(a, pos, caps)
            }
            PatNode::Behind(p, len) => {
                if pos < *len {
                    return Ok(None);
                }
                let mut scratch = Vec::new();
                match self.match_node(p, pos - *len, &mut scratch)? {
                    Some(end) if end == pos => Ok(Some(pos)),
                    _ => Ok(None),
                }
            }
            PatNode::Var(key) => {
                let rule_key = key.as_key();
                let target = self
                    .grammars
                    .last()
                    .and_then(|g| g.get(&rule_key))
                    .ok_or_else(|| {
                        err_generic(format!("rule '{}' not found in grammar", rule_key))
                    })?;
                self.match_node(target, pos, caps)
            }
            PatNode::Grammar { entry, rules } => {
                let target = rules
                    .get(entry)
                    .ok_or_else(|| err_generic("grammar entry rule missing"))?;
                self.grammars.push(rules);
                let res = self.match_node(target, pos, caps);
                self.grammars.pop();
                res
            }
            PatNode::CapSimple(p) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let slice_str = String::from_utf8_lossy(&self.subject[pos..end]).into_owned();
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                caps.push(CapEntry {
                    start: pos,
                    end,
                    name: None,
                    values: vec![SteelVal::StringV(SteelString::from(slice_str))],
                });
                caps.extend(inner);
                Ok(Some(end))
            }
            PatNode::CapPos => {
                caps.push(CapEntry {
                    start: pos,
                    end: pos,
                    name: None,
                    values: vec![SteelVal::IntV((pos + 1) as isize)],
                });
                Ok(Some(pos))
            }
            PatNode::CapConst(vals) => {
                caps.push(CapEntry {
                    start: pos,
                    end: pos,
                    name: None,
                    values: vals.clone(),
                });
                Ok(Some(pos))
            }
            PatNode::CapArg(n) => {
                let val = self
                    .extra_args
                    .get(n - 1)
                    .ok_or_else(|| err_generic(format!("reference to absent extra argument #{n}")))?
                    .clone();
                caps.push(CapEntry {
                    start: pos,
                    end: pos,
                    name: None,
                    values: vec![val],
                });
                Ok(Some(pos))
            }
            PatNode::CapBack(name) => {
                let found = caps
                    .iter()
                    .rev()
                    .find(|c| c.name.as_deref() == Some(name.as_str()))
                    .map(|c| c.values.clone())
                    .ok_or_else(|| err_generic(format!("back reference '{name}' not found")))?;
                caps.push(CapEntry {
                    start: pos,
                    end: pos,
                    name: None,
                    values: found,
                });
                Ok(Some(pos))
            }
            PatNode::CapGroup(p, name) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let mut vals = Vec::new();
                for c in inner {
                    if c.name.is_none() {
                        vals.extend(c.values);
                    }
                }
                if vals.is_empty() {
                    let s = String::from_utf8_lossy(&self.subject[pos..end]).into_owned();
                    vals.push(SteelVal::StringV(SteelString::from(s)));
                }
                caps.push(CapEntry {
                    start: pos,
                    end,
                    name: name.clone(),
                    values: vals,
                });
                Ok(Some(end))
            }
            PatNode::CapTable(p) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let has_named = inner.iter().any(|c| c.name.is_some());
                let table_val = if !has_named {
                    let mut list_vals = Vec::new();
                    for c in inner {
                        list_vals.extend(c.values);
                    }
                    SteelVal::ListV(list_vals.into())
                } else {
                    let mut map = SteelMap::new();
                    let mut arr_idx: isize = 1;
                    for c in inner {
                        if let Some(name) = c.name {
                            if let Some(first) = c.values.into_iter().next() {
                                map.insert(SteelVal::StringV(SteelString::from(name)), first);
                            }
                        } else {
                            for v in c.values {
                                map.insert(SteelVal::IntV(arr_idx), v);
                                arr_idx += 1;
                            }
                        }
                    }
                    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
                };
                caps.push(CapEntry {
                    start: pos,
                    end,
                    name: None,
                    values: vec![table_val],
                });
                Ok(Some(end))
            }
            PatNode::CapSubst(p) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let mut out = String::new();
                let mut cursor = pos;
                for c in inner {
                    if c.name.is_some() {
                        continue;
                    }
                    if c.start >= cursor && c.end <= end {
                        out.push_str(&String::from_utf8_lossy(&self.subject[cursor..c.start]));
                        if let Some(first) = c.values.first() {
                            match first {
                                SteelVal::StringV(s) => out.push_str(s.as_str()),
                                SteelVal::IntV(n) => out.push_str(&n.to_string()),
                                SteelVal::NumV(f) => out.push_str(&f.to_string()),
                                _ => {
                                    return Err(err_type(
                                        "lpeg.Cs: replacement capture must be a string or number",
                                    ));
                                }
                            }
                        }
                        cursor = c.end;
                    }
                }
                if cursor <= end {
                    out.push_str(&String::from_utf8_lossy(&self.subject[cursor..end]));
                }
                caps.push(CapEntry {
                    start: pos,
                    end,
                    name: None,
                    values: vec![SteelVal::StringV(SteelString::from(out))],
                });
                Ok(Some(end))
            }
            PatNode::CapFold(p, func) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let mut iter = inner.into_iter().filter(|c| c.name.is_none());
                let first_cap = iter
                    .next()
                    .ok_or_else(|| err_generic("lpeg.Cf: no initial value"))?;
                let mut acc = first_cap
                    .values
                    .into_iter()
                    .next()
                    .ok_or_else(|| err_generic("lpeg.Cf: empty initial capture"))?;
                for c in iter {
                    let mut call_args = Vec::with_capacity(1 + c.values.len());
                    call_args.push(acc);
                    call_args.extend(c.values);
                    acc = crate::steel::runtime::call_value(func.clone(), call_args)?;
                }
                caps.push(CapEntry {
                    start: pos,
                    end,
                    name: None,
                    values: vec![acc],
                });
                Ok(Some(end))
            }
            PatNode::CapDiv(p, target) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let mut vals = Vec::new();
                for c in inner {
                    if c.name.is_none() {
                        vals.extend(c.values);
                    }
                }
                let matched_slice = String::from_utf8_lossy(&self.subject[pos..end]).into_owned();
                if vals.is_empty() {
                    vals.push(SteelVal::StringV(SteelString::from(matched_slice.clone())));
                }
                let out_vals: Vec<SteelVal> = match target {
                    DivTarget::Num(0) => Vec::new(),
                    DivTarget::Num(n) => {
                        if let Some(v) = vals.get(n - 1) {
                            vec![v.clone()]
                        } else {
                            return Err(err_generic(format!("no capture '{n}'")));
                        }
                    }
                    DivTarget::Str(tmpl) => {
                        let mut rendered = String::new();
                        let bytes = tmpl.as_bytes();
                        let mut i = 0;
                        while i < bytes.len() {
                            if bytes[i] == b'%' && i + 1 < bytes.len() {
                                let next = bytes[i + 1];
                                if next == b'%' {
                                    rendered.push('%');
                                    i += 2;
                                    continue;
                                } else if next == b'0' {
                                    rendered.push_str(&matched_slice);
                                    i += 2;
                                    continue;
                                } else if next.is_ascii_digit() {
                                    let idx = (next - b'1') as usize;
                                    let v = vals.get(idx).ok_or_else(|| {
                                        err_generic(format!(
                                            "invalid capture index %{}",
                                            next as char
                                        ))
                                    })?;
                                    match v {
                                        SteelVal::StringV(s) => rendered.push_str(s.as_str()),
                                        SteelVal::IntV(n) => rendered.push_str(&n.to_string()),
                                        SteelVal::NumV(f) => rendered.push_str(&f.to_string()),
                                        _ => {
                                            return Err(err_type(
                                                "lpeg string capture expects string or number",
                                            ));
                                        }
                                    }
                                    i += 2;
                                    continue;
                                }
                            }
                            rendered.push(bytes[i] as char);
                            i += 1;
                        }
                        vec![SteelVal::StringV(SteelString::from(rendered))]
                    }
                    DivTarget::Table(tbl) => {
                        let key = &vals[0];
                        match tbl.get(key) {
                            Some(v) if !matches!(v, SteelVal::Void | SteelVal::BoolV(false)) => {
                                vec![v.clone()]
                            }
                            _ => Vec::new(),
                        }
                    }
                    DivTarget::Func(func) => {
                        let res = crate::steel::runtime::call_value(func.clone(), vals)?;
                        if matches!(res, SteelVal::Void) {
                            Vec::new()
                        } else {
                            vec![res]
                        }
                    }
                };
                if !out_vals.is_empty() {
                    caps.push(CapEntry {
                        start: pos,
                        end,
                        name: None,
                        values: out_vals,
                    });
                }
                Ok(Some(end))
            }
            PatNode::CapMatchTime(p, func) => {
                let cap_mark = caps.len();
                let Some(end) = self.match_node(p, pos, caps)? else {
                    caps.truncate(cap_mark);
                    return Ok(None);
                };
                let inner: Vec<CapEntry> = caps.drain(cap_mark..).collect();
                let mut call_args = Vec::with_capacity(2 + inner.len());
                call_args.push(SteelVal::StringV(SteelString::from(self.subject_str)));
                call_args.push(SteelVal::IntV((end + 1) as isize));
                for c in inner {
                    if c.name.is_none() {
                        call_args.extend(c.values);
                    }
                }
                let res = crate::steel::runtime::call_value(func.clone(), call_args)?;
                match res {
                    SteelVal::BoolV(false) | SteelVal::Void => Ok(None),
                    SteelVal::BoolV(true) => Ok(Some(end)),
                    SteelVal::IntV(new_pos) => {
                        let idx = new_pos - 1;
                        if idx < (end as isize) || (idx as usize) > self.subject.len() {
                            return Err(err_generic(
                                "invalid position returned by match-time capture",
                            ));
                        }
                        Ok(Some(idx as usize))
                    }
                    SteelVal::ListV(list) => {
                        let items: Vec<SteelVal> = list.iter().cloned().collect();
                        if items.is_empty() {
                            return Ok(None);
                        }
                        let new_end = match &items[0] {
                            SteelVal::BoolV(false) | SteelVal::Void => return Ok(None),
                            SteelVal::BoolV(true) => end,
                            SteelVal::IntV(new_pos) => {
                                let idx = new_pos - 1;
                                if idx < (end as isize) || (idx as usize) > self.subject.len() {
                                    return Err(err_generic(
                                        "invalid position returned by match-time capture",
                                    ));
                                }
                                idx as usize
                            }
                            _ => return Ok(None),
                        };
                        if items.len() > 1 {
                            caps.push(CapEntry {
                                start: pos,
                                end: new_end,
                                name: None,
                                values: items[1..].to_vec(),
                            });
                        }
                        Ok(Some(new_end))
                    }
                    _ => Ok(None),
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Builtin functions
// ---------------------------------------------------------------------------

fn lpeg_p(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/P: expected 1 argument"));
    }
    LpegPattern(to_pattern(&args[0])?).into_val()
}

fn lpeg_b(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/B: expected 1 argument"));
    }
    let p = to_pattern(&args[0])?;
    if has_captures(&p) {
        return Err(err_generic("lpeg/B: pattern may not have captures"));
    }
    let len = fixed_len(&p, None, 0)
        .ok_or_else(|| err_generic("lpeg/B: pattern may not have fixed length"))?;
    LpegPattern::new(PatNode::Behind(p, len)).into_val()
}

fn lpeg_r(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() {
        return LpegPattern::new(PatNode::False).into_val();
    }
    let mut table = [false; 256];
    for arg in args {
        let SteelVal::StringV(s) = arg else {
            return Err(err_type("lpeg/R: range must be a 2-character string"));
        };
        let bytes = s.as_bytes();
        if bytes.len() != 2 {
            return Err(err_generic("lpeg/R: range must have two characters"));
        }
        if bytes[0] <= bytes[1] {
            for b in bytes[0]..=bytes[1] {
                table[b as usize] = true;
            }
        }
    }
    LpegPattern::new(PatNode::Set(table)).into_val()
}

fn lpeg_s(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/S: expected 1 argument"));
    }
    let SteelVal::StringV(s) = &args[0] else {
        return Err(err_type("lpeg/S: expected string"));
    };
    if s.is_empty() {
        return LpegPattern::new(PatNode::False).into_val();
    }
    let mut table = [false; 256];
    for &b in s.as_bytes() {
        table[b as usize] = true;
    }
    LpegPattern::new(PatNode::Set(table)).into_val()
}

fn lpeg_v(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/V: expected 1 argument"));
    }
    let key = RuleKey::from_steel(&args[0])?;
    LpegPattern::new(PatNode::Var(key)).into_val()
}

fn make_class_pat(pred: fn(u8) -> bool) -> Result<SteelVal, SteelErr> {
    let mut table = [false; 256];
    for b in 0u8..=255 {
        table[b as usize] = pred(b);
    }
    LpegPattern::new(PatNode::Set(table)).into_val()
}

fn lpeg_locale(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() > 1 {
        return Err(err_arity("lpeg/locale: expected 0 or 1 argument"));
    }
    let mut map = if let Some(SteelVal::HashMapV(existing)) = args.first() {
        let mut cloned = SteelMap::new();
        for (k, v) in existing.iter() {
            cloned.insert(k.clone(), v.clone());
        }
        cloned
    } else {
        SteelMap::new()
    };
    type CharClass = (&'static str, fn(u8) -> bool);
    let classes: [CharClass; 11] = [
        ("alnum", |b| b.is_ascii_alphanumeric()),
        ("alpha", |b| b.is_ascii_alphabetic()),
        ("cntrl", |b| b.is_ascii_control()),
        ("digit", |b| b.is_ascii_digit()),
        ("graph", |b| b.is_ascii_graphic()),
        ("lower", |b| b.is_ascii_lowercase()),
        ("print", |b| b.is_ascii_graphic() || b == b' '),
        ("punct", |b| b.is_ascii_punctuation()),
        ("space", |b| {
            matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
        }),
        ("upper", |b| b.is_ascii_uppercase()),
        ("xdigit", |b| b.is_ascii_hexdigit()),
    ];
    for (name, pred) in classes {
        map.insert(
            SteelVal::StringV(SteelString::from(name)),
            make_class_pat(pred)?,
        );
    }
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
}

fn lpeg_c(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/C: expected 1 argument"));
    }
    LpegPattern::new(PatNode::CapSimple(to_pattern(&args[0])?)).into_val()
}

fn lpeg_carg(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/Carg: expected 1 argument"));
    }
    let SteelVal::IntV(n) = args[0] else {
        return Err(err_type("lpeg/Carg: expected positive integer"));
    };
    if n <= 0 {
        return Err(err_generic("lpeg/Carg: index out of bounds"));
    }
    LpegPattern::new(PatNode::CapArg(n as usize)).into_val()
}

fn lpeg_cb(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/Cb: expected 1 argument"));
    }
    let name = match &args[0] {
        SteelVal::StringV(s) => s.to_string(),
        other => other.to_string(),
    };
    LpegPattern::new(PatNode::CapBack(name)).into_val()
}

fn lpeg_cc(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    LpegPattern::new(PatNode::CapConst(args.to_vec())).into_val()
}

fn lpeg_cf(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(err_arity("lpeg/Cf: expected 2 arguments (patt, func)"));
    }
    if !is_callable(&args[1]) {
        return Err(err_type("lpeg/Cf: second argument must be a function"));
    }
    LpegPattern::new(PatNode::CapFold(to_pattern(&args[0])?, args[1].clone())).into_val()
}

fn lpeg_cg(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if !(1..=2).contains(&args.len()) {
        return Err(err_arity("lpeg/Cg: expected 1 or 2 arguments"));
    }
    let name = match args.get(1) {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => None,
        Some(SteelVal::StringV(s)) => Some(s.to_string()),
        Some(other) => Some(other.to_string()),
    };
    LpegPattern::new(PatNode::CapGroup(to_pattern(&args[0])?, name)).into_val()
}

fn lpeg_cmt(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(err_arity("lpeg/Cmt: expected 2 arguments (patt, fn)"));
    }
    if !is_callable(&args[1]) {
        return Err(err_type("lpeg/Cmt: second argument must be a function"));
    }
    LpegPattern::new(PatNode::CapMatchTime(
        to_pattern(&args[0])?,
        args[1].clone(),
    ))
    .into_val()
}

fn lpeg_cp(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if !args.is_empty() {
        return Err(err_arity("lpeg/Cp: expected 0 arguments"));
    }
    LpegPattern::new(PatNode::CapPos).into_val()
}

fn lpeg_cs(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/Cs: expected 1 argument"));
    }
    LpegPattern::new(PatNode::CapSubst(to_pattern(&args[0])?)).into_val()
}

fn lpeg_ct(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/Ct: expected 1 argument"));
    }
    LpegPattern::new(PatNode::CapTable(to_pattern(&args[0])?)).into_val()
}

fn lpeg_type(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/type: expected 1 argument"));
    }
    if LpegPattern::from_steelval(&args[0]).is_ok() {
        Ok(SteelVal::StringV(SteelString::from("pattern")))
    } else {
        Ok(SteelVal::BoolV(false))
    }
}

fn lpeg_version(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if !args.is_empty() {
        return Err(err_arity("lpeg/version: expected 0 arguments"));
    }
    Ok(SteelVal::StringV(SteelString::from("LPeg 1.1.0")))
}

fn lpeg_setmaxstack(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/setmaxstack: expected 1 argument"));
    }
    let SteelVal::IntV(n) = args[0] else {
        return Err(err_type("lpeg/setmaxstack: expected integer"));
    };
    if n > 0 {
        MAX_STACK.with(|c| c.set(n as usize));
    }
    Ok(SteelVal::Void)
}

// Combinators
fn lpeg_seq(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() {
        return LpegPattern::new(PatNode::True).into_val();
    }
    let mut parts = Vec::with_capacity(args.len());
    for a in args {
        let p = to_pattern(a)?;
        if let PatNode::Seq(sub) = p.as_ref() {
            parts.extend(sub.iter().cloned());
        } else {
            parts.push(p);
        }
    }
    if parts.len() == 1 {
        LpegPattern(parts.pop().unwrap()).into_val()
    } else {
        LpegPattern::new(PatNode::Seq(parts)).into_val()
    }
}

fn lpeg_choice(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() {
        return LpegPattern::new(PatNode::False).into_val();
    }
    let mut alts = Vec::with_capacity(args.len());
    for a in args {
        let p = to_pattern(a)?;
        if let PatNode::Choice(sub) = p.as_ref() {
            alts.extend(sub.iter().cloned());
        } else {
            alts.push(p);
        }
    }
    if alts.len() == 1 {
        LpegPattern(alts.pop().unwrap()).into_val()
    } else {
        LpegPattern::new(PatNode::Choice(alts)).into_val()
    }
}

fn lpeg_diff(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(err_arity("lpeg/diff: expected 2 arguments"));
    }
    LpegPattern::new(PatNode::Diff(to_pattern(&args[0])?, to_pattern(&args[1])?)).into_val()
}

fn lpeg_not(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/not: expected 1 argument"));
    }
    LpegPattern::new(PatNode::Not(to_pattern(&args[0])?)).into_val()
}

fn lpeg_and(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(err_arity("lpeg/and: expected 1 argument"));
    }
    LpegPattern::new(PatNode::And(to_pattern(&args[0])?)).into_val()
}

fn lpeg_rep(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(err_arity("lpeg/rep: expected 2 arguments (patt, n)"));
    }
    let p = to_pattern(&args[0])?;
    let SteelVal::IntV(n) = args[1] else {
        return Err(err_type("lpeg/rep: second argument must be an integer"));
    };
    if n >= 0 {
        LpegPattern::new(PatNode::RepMin(p, n as usize)).into_val()
    } else {
        LpegPattern::new(PatNode::RepMax(p, n.unsigned_abs())).into_val()
    }
}

fn lpeg_div(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(err_arity("lpeg/div: expected 2 arguments (patt, target)"));
    }
    let p = to_pattern(&args[0])?;
    let target = match &args[1] {
        SteelVal::StringV(s) => DivTarget::Str(s.to_string()),
        SteelVal::IntV(n) if *n >= 0 => DivTarget::Num(*n as usize),
        SteelVal::HashMapV(h) => DivTarget::Table(h.clone()),
        v if is_callable(v) => DivTarget::Func(v.clone()),
        _ => {
            return Err(err_type(
                "lpeg/div: target must be string, non-negative integer, hash, or function",
            ));
        }
    };
    LpegPattern::new(PatNode::CapDiv(p, target)).into_val()
}

fn lpeg_match_impl(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 {
        return Err(err_arity(
            "lpeg/match: expected at least 2 arguments (patt, subject, ...)",
        ));
    }
    let pat = to_pattern(&args[0])?;
    let SteelVal::StringV(subj) = &args[1] else {
        return Err(err_type("lpeg/match: subject must be a string"));
    };
    let bytes = subj.as_bytes();
    let len = bytes.len();
    let start_pos: usize = match args.get(2) {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => 0,
        Some(SteelVal::IntV(init)) => {
            let rel = if *init < 0 {
                (len as isize) + 1 + *init
            } else {
                *init
            };
            if rel <= 1 {
                0
            } else if (rel as usize) > len + 1 {
                return Ok(SteelVal::BoolV(false));
            } else {
                (rel - 1) as usize
            }
        }
        _ => return Err(err_type("lpeg/match: init must be an integer")),
    };
    let extra = if args.len() > 3 { &args[3..] } else { &[] };
    let max_stack = MAX_STACK.with(Cell::get);
    let mut ctx = MatchCtx {
        subject: bytes,
        subject_str: subj.as_str(),
        extra_args: extra,
        max_stack,
        depth: 0,
        grammars: Vec::new(),
    };
    let mut caps = Vec::new();
    let Some(end) = ctx.match_node(&pat, start_pos, &mut caps)? else {
        return Ok(SteelVal::BoolV(false));
    };
    let mut flat = Vec::new();
    for c in caps {
        if c.name.is_none() {
            flat.extend(c.values);
        }
    }
    if flat.is_empty() {
        Ok(SteelVal::IntV((end + 1) as isize))
    } else if flat.len() == 1 {
        Ok(flat.pop().unwrap())
    } else {
        Ok(SteelVal::ListV(flat.into()))
    }
}

fn lpeg_match_ctx(ctx: &mut VmCore<'_>, args: &[SteelVal]) -> Option<Result<SteelVal, SteelErr>> {
    let _vm = crate::steel::push_vm_core(ctx);
    Some(lpeg_match_impl(args))
}

fn reg_ref(
    module: &mut BuiltInModule,
    name: &'static str,
    func: fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
    arity: Arity,
) {
    module.register_native_fn_definition(NativeFunctionDefinition {
        name,
        aliases: &[],
        func: BuiltInFunctionType::Reference(func),
        arity,
        doc: None,
        is_const: false,
        signature: None,
    });
}

pub(crate) fn build_lpeg_module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/lpeg");
    reg_ref(&mut m, "lpeg/P", lpeg_p, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/B", lpeg_b, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/R", lpeg_r, Arity::AtLeast(0));
    reg_ref(&mut m, "lpeg/S", lpeg_s, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/V", lpeg_v, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/locale", lpeg_locale, Arity::Range(0, 1));
    reg_ref(&mut m, "lpeg/C", lpeg_c, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/Carg", lpeg_carg, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/Cb", lpeg_cb, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/Cc", lpeg_cc, Arity::AtLeast(0));
    reg_ref(&mut m, "lpeg/Cf", lpeg_cf, Arity::Exact(2));
    reg_ref(&mut m, "lpeg/Cg", lpeg_cg, Arity::Range(1, 2));
    reg_ref(&mut m, "lpeg/Cmt", lpeg_cmt, Arity::Exact(2));
    reg_ref(&mut m, "lpeg/Cp", lpeg_cp, Arity::Exact(0));
    reg_ref(&mut m, "lpeg/Cs", lpeg_cs, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/Ct", lpeg_ct, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/type", lpeg_type, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/version", lpeg_version, Arity::Exact(0));
    reg_ref(
        &mut m,
        "lpeg/setmaxstack",
        lpeg_setmaxstack,
        Arity::Exact(1),
    );
    reg_ref(&mut m, "lpeg/seq", lpeg_seq, Arity::AtLeast(0));
    reg_ref(&mut m, "lpeg/choice", lpeg_choice, Arity::AtLeast(0));
    reg_ref(&mut m, "lpeg/diff", lpeg_diff, Arity::Exact(2));
    reg_ref(&mut m, "lpeg/not", lpeg_not, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/and", lpeg_and, Arity::Exact(1));
    reg_ref(&mut m, "lpeg/rep", lpeg_rep, Arity::Exact(2));
    reg_ref(&mut m, "lpeg/div", lpeg_div, Arity::Exact(2));
    m.register_native_fn_definition(NativeFunctionDefinition {
        name: "lpeg/match",
        aliases: &[],
        func: BuiltInFunctionType::Context(lpeg_match_ctx),
        arity: Arity::AtLeast(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_pattern_matching() {
        let p = lpeg_seq(&[
            lpeg_rep(&[
                lpeg_r(&[SteelVal::StringV("az".into())]).unwrap(),
                SteelVal::IntV(1),
            ])
            .unwrap(),
            lpeg_p(&[SteelVal::IntV(-1)]).unwrap(),
        ])
        .unwrap();
        assert_eq!(
            lpeg_match_impl(&[p.clone(), SteelVal::StringV("hello".into())]).unwrap(),
            SteelVal::IntV(6)
        );
        assert_eq!(
            lpeg_match_impl(&[p, SteelVal::StringV("1hello".into())]).unwrap(),
            SteelVal::BoolV(false)
        );
    }

    #[test]
    fn behind_and_set_and_captures() {
        let pat = lpeg_seq(&[
            lpeg_p(&[SteelVal::StringV("ab".into())]).unwrap(),
            lpeg_b(&[SteelVal::StringV("ab".into())]).unwrap(),
            lpeg_c(&[lpeg_s(&[SteelVal::StringV("xyz".into())]).unwrap()]).unwrap(),
        ])
        .unwrap();
        assert_eq!(
            lpeg_match_impl(&[pat, SteelVal::StringV("aby".into())]).unwrap(),
            SteelVal::StringV("y".into())
        );
    }
}
