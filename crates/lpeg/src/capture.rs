//! Capture evaluation.
//!
//! During a match the machine only records captures in a flat list: an
//! *open* entry when a capture starts, a *close* entry when it ends, or a
//! single *full* entry for a capture whose extent is known when it is
//! recorded. Backtracking truncates the list. After a successful match (or
//! when a match-time capture closes) the list is walked to produce values.
//!
//! Semantics, from the LPeg manual and black-box tests of LPeg 1.0.1:
//!
//! * a capture that needs "the values of `patt`" (anonymous group,
//!   function, query and numbered captures, back references) uses the
//!   whole match when `patt` produced no value;
//! * a named group produces no value where it stands; its values are used
//!   by table captures (first value only) and back references;
//! * a back reference finds the last complete group with its key that is
//!   not inside another complete capture (re-evaluating the group);
//! * a string capture numbers the nested captures in order, descending
//!   into simple captures only; `%0` is the whole match, `%` followed by a
//!   non-digit is that character;
//! * a substitution capture replaces the match of each nested capture that
//!   has a value by its first value, which must be a string or a number;
//! * a fold capture starts from the first value of its first nested
//!   capture and calls the function with the accumulator and the values of
//!   each following capture.

use super::compile::Program;
use super::constant::Constant;
use super::stack::{MatchError, Stack, Type};
use super::tree::Cap;

/// A longer capture is never a full one in LPeg (`UCHAR_MAX`).
const MAX_FULL: usize = 255;

/// Maximum nesting of captures during evaluation.
const MAX_NEST: u32 = 201;

/// Kind of a capture-list entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// Start of a capture with nested entries (`idx` is its definition).
    Open,
    /// End of the innermost open capture.
    Close,
    /// A capture without nested entries (`idx` is its definition).
    Full,
    /// Values produced by a match-time capture (`idx..idx+n` in the
    /// dynamic value list).
    Dyn,
}

/// A capture-list entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub kind: Kind,
    /// Start position (0-based); for `Close`, the end position.
    pub pos: usize,
    /// Length of the match for `Full` and `Dyn` entries.
    pub len: usize,
    pub idx: u32,
    pub n: u32,
}

/// Evaluates captures. Their values are pushed on the Lua stack.
pub(crate) struct Eval<'a, S> {
    pub stack: S,
    pub frame: Frame,
    pub caps: &'a [Entry],
    pub subject: &'a [u8],
    pub prog: &'a Program,
    pub depth: u32,
    /// Top of the stack below the first value that an accumulator capture may
    /// replace.
    pub base: i32,
    /// Whether an accumulator capture has replaced a value.
    pub accumulated: bool,
    /// Where the capture evaluated last ends. Next to the number of values in
    /// the results it would take them out of the registers.
    pub end: usize,
}

/// Where the match function keeps its values on the Lua stack: the call's
/// arguments, the pattern's environment, two slots the original uses for its
/// own bookkeeping, then the values of match-time captures.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub arguments: i32,
}

impl Frame {
    /// Arguments of `lpeg.match` before the ones `lpeg.Carg` counts.
    const FIXED: i32 = 3;

    pub fn environment(self) -> i32 {
        self.arguments + 1
    }

    /// Index of the last slot below the match-time values.
    pub fn dynamic_base(self) -> i32 {
        self.arguments + 4
    }
}

/// Keys of the pattern environment's array part.
pub(crate) const ENV_PROGRAM: i32 = 1;
pub(crate) const ENV_EQUAL: i32 = 2;
pub(crate) const ENV_INDEX: i32 = 3;
/// The first key of the values that the program's captures use.
pub(crate) const ENV_CONSTANTS: i32 = 4;

/// One entry of a string capture's index.
#[derive(Clone, Copy)]
struct StrCap {
    idx: usize,
    start: usize,
    end: usize,
    simple: bool,
}

impl<'a, S: Stack> Eval<'a, S> {
    fn reserve(&self) -> Result<(), MatchError> {
        if self.stack.reserve(4) {
            Ok(())
        } else {
            Err("stack overflow (too many captures)".into())
        }
    }

    /// Pushes a value a capture was built with.
    pub fn push_constant(&self, constant: &Constant) {
        constant.push(self.stack, self.frame.environment());
    }

    /// Calls the function at `function` with the values above it.
    pub fn call(&self, function: i32) -> Result<i32, MatchError> {
        self.call_with(function, self.stack.top() - function)
    }

    /// Calls the function at `function` with the `arguments` values above it.
    fn call_with(&self, function: i32, arguments: i32) -> Result<i32, MatchError> {
        if self.stack.call(arguments) {
            Ok(self.stack.top() - function + 1)
        } else {
            Err(MatchError::Raised)
        }
    }

    /// Calls one of the environment's helper functions with the values from
    /// `first` up, which its result replaces.
    fn helper(&self, key: i32, first: i32) -> Result<(), MatchError> {
        self.stack.raw_geti(self.frame.environment(), key);
        self.stack.insert(first);
        self.call(first)?;
        self.stack.set_top(first);
        Ok(())
    }

    /// Evaluates the captures in `from..to` (complete captures at the
    /// same level), appending their values to `out`.
    pub fn eval_range(&mut self, from: usize, to: usize) -> Result<(), MatchError> {
        let mut i = from;
        while i < to {
            self.push_capture(&mut i)?;
        }
        Ok(())
    }

    fn sub(&self, start: usize, end: usize) {
        let len = self.subject.len();
        self.stack
            .push_bytes(&self.subject[start.min(len)..end.min(len)]);
    }

    fn cap_def(&self, e: &Entry) -> &'a Cap {
        &self.prog.caps[e.idx as usize]
    }

    /// Skips the capture at `*i`; returns its end position.
    fn skip(&self, i: &mut usize) -> usize {
        let e = self.caps[*i];
        match e.kind {
            Kind::Full | Kind::Dyn => {
                *i += 1;
                e.pos + e.len
            }
            Kind::Close => {
                *i += 1;
                e.pos
            }
            Kind::Open => {
                let mut depth = 0usize;
                loop {
                    *i += 1;
                    let c = self.caps[*i];
                    match c.kind {
                        Kind::Open => depth += 1,
                        Kind::Close => {
                            if depth == 0 {
                                *i += 1;
                                return c.pos;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Evaluates the nested captures of the capture at `*i`, advancing past
    /// it. Returns the number of values pushed.
    fn push_nested(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        let e = self.caps[*i];
        *i += 1;
        if e.kind != Kind::Open {
            self.end = e.pos + e.len;
            return Ok(0);
        }
        let mut n = 0;
        while self.caps[*i].kind != Kind::Close {
            n += self.push_capture(i)?;
        }
        self.end = self.caps[*i].pos;
        *i += 1;
        Ok(n)
    }

    /// Like [`push_nested`](Self::push_nested), but pushes the whole match
    /// when there are no nested values.
    fn push_nested_or_match(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        let start = self.caps[*i].pos;
        let n = self.push_nested(i)?;
        if n == 0 {
            self.sub(start, self.end);
            return Ok(1);
        }
        Ok(n)
    }

    /// Pushes the values of the capture at `*i` and advances past it.
    /// Returns the number of values.
    pub fn push_capture(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        self.reserve()?;
        let e = self.caps[*i];
        if self.depth >= MAX_NEST || e.kind == Kind::Open && !super::stack_ok() {
            return Err("subcapture nesting too deep".into());
        }
        if e.kind == Kind::Full && matches!(self.cap_def(&e), Cap::Simple) {
            *i += 1;
            self.end = e.pos + e.len;
            self.sub(e.pos, self.end);
            return Ok(1);
        }
        self.depth += 1;
        let r = self.push_capture_inner(i);
        self.depth -= 1;
        r
    }

    fn push_capture_inner(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        let e = self.caps[*i];
        match e.kind {
            Kind::Dyn => {
                *i += 1;
                let first = self.frame.dynamic_base() + 1 + e.idx as i32;
                for index in first..first + e.n as i32 {
                    self.reserve()?;
                    self.stack.push_copy(index);
                }
                self.end = e.pos + e.len;
                return Ok(e.n as usize);
            }
            Kind::Close => {
                *i += 1;
                self.end = e.pos;
                return Ok(0);
            }
            _ => {}
        }
        match self.cap_def(&e) {
            Cap::Simple => {
                let slot = self.stack.top() + 1;
                let n = self.push_nested(i)?;
                self.sub(e.pos, self.end);
                self.stack.insert(slot);
                Ok(n + 1)
            }
            Cap::Position => {
                self.end = self.skip(i);
                self.stack.push_number((e.pos + 1) as f64);
                Ok(1)
            }
            Cap::Const(values) => {
                self.end = self.skip(i);
                for value in values.iter() {
                    self.reserve()?;
                    self.push_constant(value);
                }
                Ok(values.len())
            }
            Cap::Arg(k) => {
                self.end = self.skip(i);
                let index = Frame::FIXED + *k as i32;
                if index > self.frame.arguments {
                    return Err(format!("reference to absent extra argument #{k}").into());
                }
                self.stack.push_copy(index);
                Ok(1)
            }
            Cap::Back(key) => {
                let mut group = self.find_back(*i, key)?;
                let end = self.skip(i);
                let n = self.push_nested_or_match(&mut group)?;
                self.end = end;
                Ok(n)
            }
            Cap::Group(None) | Cap::RunTime(_) => self.push_nested_or_match(i),
            Cap::Group(Some(_)) => {
                self.end = self.skip(i);
                Ok(0)
            }
            Cap::Table => self.table(i),
            Cap::Subst => self.subst(i),
            Cap::Fold(f) => self.fold(i, f),
            Cap::Accumulator(function) => {
                let previous = self.stack.top();
                if previous <= self.base {
                    return Err("no previous value for accumulator capture".into());
                }
                self.push_constant(function);
                self.stack.push_copy(previous);
                self.push_nested_or_match(i)?;
                self.call(previous + 1)?;
                self.stack.set_top(previous + 1);
                self.stack.replace(previous);
                self.accumulated = true;
                Ok(0)
            }
            Cap::Num(k) => {
                let k = *k as usize;
                if k == 0 {
                    self.end = self.skip(i);
                    return Ok(0);
                }
                let first = self.stack.top() + 1;
                let n = self.push_nested_or_match(i)?;
                if k > n {
                    return Err(format!("no capture '{k}'").into());
                }
                self.stack.push_copy(first + k as i32 - 1);
                self.stack.replace(first);
                self.stack.set_top(first);
                Ok(1)
            }
            Cap::Str(fmt) => self.string(i, fmt),
            Cap::Query(table) => {
                let first = self.stack.top() + 1;
                self.push_nested_or_match(i)?;
                self.stack.set_top(first);
                self.push_constant(table);
                self.stack.insert(first);
                if self.stack.type_at(first) == Type::Table && !self.stack.has_metatable(first) {
                    self.stack.raw_get(first);
                    self.stack.replace(first);
                } else {
                    self.helper(ENV_INDEX, first)?;
                }
                if self.stack.type_at(first) == Type::Nil {
                    self.stack.set_top(first - 1);
                    return Ok(0);
                }
                Ok(1)
            }
            Cap::Func(function) => {
                let first = self.stack.top() + 1;
                self.push_constant(function);
                let n = self.push_nested_or_match(i)?;
                Ok(self.call_with(first, n as i32)? as usize)
            }
        }
    }

    /// Whether `e` is a group named by the value on the top of the stack.
    fn is_group_named(&self, e: &Entry) -> Result<bool, MatchError> {
        let stack = self.stack;
        let key = stack.top();
        if !matches!(e.kind, Kind::Open | Kind::Full) {
            return Ok(false);
        }
        match self.cap_def(e) {
            Cap::Group(Some(group)) => {
                self.push_constant(group);
                let kind = stack.type_at(key);
                let equal = if stack.raw_equal(key, key + 1) {
                    true
                } else if kind == Type::Cdata
                    || stack.type_at(key + 1) == Type::Cdata
                    || kind == stack.type_at(key + 1)
                        && matches!(kind, Type::Table | Type::Userdata)
                {
                    // LuaJIT also applies equality metamethods.
                    stack.push_copy(key);
                    self.helper(ENV_EQUAL, key + 1)?;
                    stack.bool_at(key + 1)
                } else {
                    false
                };
                stack.set_top(key);
                Ok(equal)
            }
            Cap::Group(None) => Ok(stack.type_at(key) == Type::Nil),
            _ => Ok(false),
        }
    }

    /// Finds the group a back reference at `i` refers to.
    fn find_back(&self, i: usize, key: &Constant) -> Result<usize, MatchError> {
        self.push_constant(key);
        let slot = self.stack.top();
        let mut j = i;
        while j > 0 {
            j -= 1;
            let e = self.caps[j];
            match e.kind {
                Kind::Close => {
                    // Find the matching open entry.
                    let mut depth = 0usize;
                    let mut k = j;
                    loop {
                        k -= 1;
                        match self.caps[k].kind {
                            Kind::Close => depth += 1,
                            Kind::Open => {
                                if depth == 0 {
                                    break;
                                }
                                depth -= 1;
                            }
                            _ => {}
                        }
                    }
                    j = k;
                }
                Kind::Full => {}
                // An open entry here encloses the reference.
                Kind::Open | Kind::Dyn => continue,
            }
            if self.is_group_named(&self.caps[j])? {
                self.stack.set_top(slot - 1);
                return Ok(j);
            }
        }
        let name = match self.stack.type_at(slot) {
            Type::String | Type::Number => {
                String::from_utf8_lossy(self.stack.bytes_at(slot)).into_owned()
            }
            _ => "(null)".into(),
        };
        Err(format!("back reference '{name}' not found").into())
    }

    fn table(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        let entry = self.caps[*i];
        self.stack.new_table();
        let table = self.stack.top();
        *i += 1;
        if entry.kind != Kind::Open {
            self.end = entry.pos + entry.len;
            return Ok(1);
        }
        let mut length = 0;
        while self.caps[*i].kind != Kind::Close {
            let capture = self.caps[*i];
            if capture.kind != Kind::Dyn
                && let Cap::Group(Some(key)) = self.cap_def(&capture)
            {
                self.push_constant(key);
                let n = self.push_nested_or_match(i)?;
                self.table_slot(table)?;
                if n > 1 {
                    self.stack.set_top(table + 2);
                }
                self.stack.raw_set(table);
            } else {
                let count = self.push_capture(i)? as i32;
                if count > 0 {
                    self.table_slot(table)?;
                }
                for index in (1..=count).rev() {
                    self.stack.raw_seti(table, length + index);
                }
                length += count;
            }
        }
        self.end = self.caps[*i].pos;
        *i += 1;
        Ok(1)
    }

    /// An accumulator capture may have replaced the table.
    fn table_slot(&self, table: i32) -> Result<(), MatchError> {
        if !self.accumulated {
            return Ok(());
        }
        match self.stack.type_at(table) {
            Type::Table => Ok(()),
            kind => Err(format!("attempt to index a {} value", kind.name()).into()),
        }
    }

    /// Appends the string form of the value at `index` (strings and numbers).
    fn append_value(&self, buf: &mut Vec<u8>, index: i32, what: &str) -> Result<(), MatchError> {
        match self.stack.type_at(index) {
            Type::String | Type::Number => {
                buf.extend_from_slice(self.stack.bytes_at(index));
                Ok(())
            }
            kind => Err(format!("invalid {what} value (a {})", kind.name()).into()),
        }
    }

    fn subst(&mut self, i: &mut usize) -> Result<usize, MatchError> {
        let e = self.caps[*i];
        *i += 1;
        if e.kind != Kind::Open {
            self.end = e.pos + e.len;
            self.sub(e.pos, self.end);
            return Ok(1);
        }
        let mut buf = Vec::new();
        let mut cur = e.pos;
        while self.caps[*i].kind != Kind::Close {
            let capture = self.caps[*i];
            if capture.kind != Kind::Dyn && matches!(self.cap_def(&capture), Cap::Accumulator(_)) {
                return Err("invalid context for an accumulator capture".into());
            }
            let start = capture.pos;
            if capture.kind != Kind::Dyn
                && let Cap::Str(format) = self.cap_def(&capture)
            {
                buf.extend_from_slice(&self.subject[cur.min(start)..start]);
                cur = self.append_string(i, format, &mut buf)?;
                continue;
            }
            let base = self.stack.top();
            let n = self.push_capture(i)?;
            if start > cur {
                buf.extend_from_slice(&self.subject[cur..start]);
                cur = start;
            }
            if n > 0 {
                self.append_value(&mut buf, base + 1, "replacement")?;
                cur = cur.max(self.end);
            }
            self.stack.set_top(base);
        }
        let end = self.caps[*i].pos;
        *i += 1;
        if end > cur {
            buf.extend_from_slice(&self.subject[cur..end]);
        }
        self.stack.push_bytes(&buf);
        self.end = end;
        Ok(1)
    }

    fn fold(&mut self, i: &mut usize, function: &Constant) -> Result<usize, MatchError> {
        let e = self.caps[*i];
        *i += 1;
        let no_init = || "no initial value for fold capture".into();
        // LPeg takes the entry after the one of the fold. When that is a full
        // capture, it is the next one at the same level.
        if e.kind != Kind::Open && e.len >= MAX_FULL
            || self
                .caps
                .get(*i)
                .is_none_or(|next| next.kind == Kind::Close)
        {
            return Err(no_init());
        }
        let accumulator = self.stack.top() + 1;
        let n = self.push_capture(i)?;
        if n == 0 {
            return Err(no_init());
        }
        self.stack.set_top(accumulator);
        if e.kind != Kind::Open {
            self.end = e.pos + e.len;
            return Ok(1);
        }
        while self.caps[*i].kind != Kind::Close {
            self.push_constant(function);
            self.stack.insert(accumulator);
            self.push_capture(i)?;
            self.call(accumulator)?;
            self.stack.set_top(accumulator);
        }
        self.end = self.caps[*i].pos;
        *i += 1;
        Ok(1)
    }

    /// Collects the nested captures a string capture can refer to.
    fn collect_strcaps(&self, i: &mut usize, list: &mut Vec<StrCap>) -> Result<(), MatchError> {
        if !super::stack_ok() {
            return Err("subcapture nesting too deep".into());
        }
        // `*i` is the first nested entry; stop at the closing entry.
        while self.caps[*i].kind != Kind::Close {
            let c = self.caps[*i];
            let idx = *i;
            let simple = c.kind != Kind::Dyn && matches!(self.cap_def(&c), Cap::Simple);
            let slot = list.len();
            if slot < 9 {
                list.push(StrCap {
                    idx,
                    start: c.pos,
                    end: c.pos,
                    simple,
                });
            }
            let end = if simple && c.kind == Kind::Open {
                *i += 1;
                self.collect_strcaps(i, list)?;
                let end = self.caps[*i].pos;
                *i += 1;
                end
            } else {
                self.skip(i)
            };
            if slot < 9 {
                list[slot].end = end;
            }
        }
        Ok(())
    }

    fn string(&mut self, i: &mut usize, fmt: &[u8]) -> Result<usize, MatchError> {
        let mut buf = Vec::with_capacity(fmt.len());
        self.end = self.append_string(i, fmt, &mut buf)?;
        self.stack.push_bytes(&buf);
        Ok(1)
    }

    /// Appends the text of the string capture at `*i` and advances past it.
    /// Returns its end position.
    fn append_string(
        &mut self,
        i: &mut usize,
        fmt: &[u8],
        buf: &mut Vec<u8>,
    ) -> Result<usize, MatchError> {
        let e = self.caps[*i];
        // The captures `%1` to `%9` stand for.
        let mut list = Vec::new();
        *i += 1;
        let end = if e.kind == Kind::Open {
            self.collect_strcaps(i, &mut list)?;
            let end = self.caps[*i].pos;
            *i += 1;
            end
        } else {
            e.pos + e.len
        };
        let mut k = 0;
        while k < fmt.len() {
            let c = fmt[k];
            k += 1;
            if c != b'%' {
                buf.push(c);
                continue;
            }
            let Some(&d) = fmt.get(k) else {
                // A trailing '%' stands for the string's terminating zero.
                buf.push(0);
                break;
            };
            k += 1;
            if !d.is_ascii_digit() {
                buf.push(d);
                continue;
            }
            let l = (d - b'0') as usize;
            if l == 0 {
                buf.extend_from_slice(&self.subject[e.pos..end]);
                continue;
            }
            let Some(&sc) = list.get(l - 1) else {
                return Err(format!("invalid capture index ({l})").into());
            };
            if sc.simple {
                buf.extend_from_slice(&self.subject[sc.start..sc.end]);
            } else {
                let base = self.stack.top();
                let mut j = sc.idx;
                let capture = self.caps[j];
                if capture.kind != Kind::Dyn
                    && matches!(self.cap_def(&capture), Cap::Accumulator(_))
                {
                    return Err("invalid context for an accumulator capture".into());
                }
                let n = self.push_capture(&mut j)?;
                if n == 0 {
                    return Err(format!("no values in capture index {l}").into());
                }
                self.append_value(buf, base + 1, "capture")?;
                self.stack.set_top(base);
            }
        }
        Ok(end)
    }
}
