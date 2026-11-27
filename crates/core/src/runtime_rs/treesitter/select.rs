//! Incremental selection (`vim.treesitter._select`) for the default `[n ]n [N ]N an in` keymaps.
//!
//! The selection logic runs on a plain tree of named nodes ([`SelTree`]) so it is testable
//! without an editor. It ports `_select.lua` for a single language tree; injected language
//! trees are not handled.

use core::cell::RefCell;

/// `{ start_row, start_col, end_row, end_col }`, end exclusive (`Range4`).
pub(crate) type Range4 = [usize; 4];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelNode {
    /// Stable within one parse of the same text (pre-order number).
    pub(crate) id: usize,
    pub(crate) range: Range4,
    pub(crate) parent: Option<usize>,
    pub(crate) children: Vec<usize>,
}

/// Named nodes of one tree; index 0 is the root.
#[derive(Debug, Clone, Default)]
pub(crate) struct SelTree {
    pub(crate) nodes: Vec<SelNode>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Parent,
    Child,
    Next,
    Prev,
    GrowNext,
    GrowPrev,
}

impl Op {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "parent" => Self::Parent,
            "child" => Self::Child,
            "next" => Self::Next,
            "prev" => Self::Prev,
            "grow_next" => Self::GrowNext,
            "grow_prev" => Self::GrowPrev,
            _ => return None,
        })
    }
}

/// `history` in `_select.lua`: the children `select_parent` walked out of, so `select_child`
/// returns to them. Valid only for the same buffer and changedtick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct History {
    key: Option<(i64, i64)>,
    current: Option<usize>,
    stack: Vec<(usize, Range4)>,
}

fn start(r: Range4) -> (usize, usize) {
    (r[0], r[1])
}

fn end(r: Range4) -> (usize, usize) {
    (r[2], r[3])
}

fn contains(outer: Range4, inner: Range4) -> bool {
    start(outer) <= start(inner) && end(inner) <= end(outer)
}

fn intercepts(a: Range4, b: Range4) -> bool {
    end(a) > start(b) && start(a) < end(b)
}

fn is_empty(r: Range4) -> bool {
    start(r) == end(r)
}

enum Lookup {
    /// The range is outside the root node.
    Outside,
    Node(usize),
}

impl SelTree {
    fn range(&self, n: usize) -> Range4 {
        self.nodes[n].range
    }

    fn id(&self, n: usize) -> usize {
        self.nodes[n].id
    }

    fn parent(&self, n: usize) -> Option<usize> {
        self.nodes[n].parent
    }

    fn children(&self, n: usize) -> &[usize] {
        &self.nodes[n].children
    }

    /// `named_descendant_for_range`: the smallest named node spanning `range`.
    fn descendant(&self, range: Range4) -> Lookup {
        if self.nodes.is_empty() || !contains(self.range(0), range) {
            return Lookup::Outside;
        }
        let mut node = 0;
        'descend: loop {
            for &child in self.children(node) {
                let r = self.range(child);
                if end(r) < end(range) {
                    continue;
                }
                if end(r) <= start(range) && !is_empty(r) {
                    continue;
                }
                if start(range) < start(r) {
                    break;
                }
                node = child;
                continue 'descend;
            }
            return Lookup::Node(node);
        }
    }

    fn normalize_up(&self, mut n: usize) -> usize {
        while let Some(p) = self.parent(n) {
            if self.range(p) != self.range(n) {
                break;
            }
            n = p;
        }
        n
    }

    fn normalize_down(&self, mut n: usize) -> usize {
        while let Some(&c) = self
            .children(n)
            .iter()
            .find(|&&c| self.range(c) == self.range(n))
        {
            n = c;
        }
        n
    }

    fn contained_in(&self, range: Range4, n: usize) -> Option<usize> {
        for &c in self.children(n) {
            let r = self.range(c);
            if is_empty(r) {
                continue;
            }
            if contains(range, r) {
                return Some(c);
            }
            if intercepts(range, r)
                && let Some(found) = self.contained_in(range, c)
            {
                return Some(found);
            }
        }
        None
    }

    fn parent_range(&self, range: Range4, hist: &mut History, key: (i64, i64)) -> Option<Range4> {
        let n = match self.descendant(range) {
            Lookup::Outside => return Some(self.range(0)),
            Lookup::Node(n) => n,
        };
        if range != self.range(n) {
            return Some(self.range(n));
        }
        let n = self.normalize_up(n);
        let p = self.parent(n)?;
        if hist.key != Some(key) || hist.current != Some(self.id(n)) {
            *hist = History {
                key: Some(key),
                ..History::default()
            };
        }
        hist.stack.push((self.id(n), self.range(n)));
        hist.current = Some(self.id(p));
        Some(self.range(p))
    }

    fn child_range(&self, range: Range4, hist: &mut History, key: (i64, i64)) -> Option<Range4> {
        let n = match self.descendant(range) {
            Lookup::Outside => return Some(self.range(0)),
            Lookup::Node(n) => self.normalize_down(n),
        };
        if range != self.range(n) {
            *hist = History::default();
            let found = self.contained_in(range, n).unwrap_or(n);
            return Some(self.range(found));
        }
        if hist.key == Some(key)
            && hist.current == Some(self.id(n))
            && let Some((id, r)) = hist.stack.pop()
        {
            hist.current = Some(id);
            return Some(r);
        }
        *hist = History::default();
        let first = self
            .children(n)
            .iter()
            .find(|&&c| !is_empty(self.range(c)))
            .copied()
            .unwrap_or(n);
        Some(self.range(first))
    }

    fn sibling_range(&self, range: Range4, prev: bool) -> Option<Range4> {
        let Lookup::Node(n) = self.descendant(range) else {
            return None;
        };
        let n = self.normalize_up(n);
        let siblings = self.children(self.parent(n)?);
        let pos = siblings.iter().position(|&c| c == n)?;
        let mut idx = if prev { pos.checked_sub(1)? } else { pos + 1 };
        while let Some(&c) = siblings.get(idx) {
            if !is_empty(self.range(c)) {
                return Some(self.range(c));
            }
            idx = if prev { idx.checked_sub(1)? } else { idx + 1 };
        }
        None
    }

    fn grow_range(&self, range: Range4, prev: bool) -> Option<Range4> {
        let Lookup::Node(n) = self.descendant(range) else {
            return None;
        };
        let n = if self.range(n) == range {
            self.parent(self.normalize_up(n))?
        } else {
            self.normalize_down(n)
        };
        let mut children = self
            .children(n)
            .iter()
            .map(|&c| self.range(c))
            .filter(|&r| !is_empty(r));
        if prev {
            children
                .rev()
                .find(|&r| start(r) < start(range))
                .map(|r| [r[0], r[1], range[2], range[3]])
        } else {
            children
                .find(|&r| end(r) > end(range))
                .map(|r| [range[0], range[1], r[2], r[3]])
        }
    }

    /// One step of `op` from `range`; `None` stops the repetition (`repeate_apply_range`).
    pub(crate) fn step(
        &self,
        op: Op,
        range: Range4,
        hist: &mut History,
        key: (i64, i64),
    ) -> Option<Range4> {
        match op {
            Op::Parent => self.parent_range(range, hist, key),
            Op::Child => self.child_range(range, hist, key),
            Op::Next => self.sibling_range(range, false),
            Op::Prev => self.sibling_range(range, true),
            Op::GrowNext => self.grow_range(range, false),
            Op::GrowPrev => self.grow_range(range, true),
        }
    }
}

thread_local! {
    static HISTORY: RefCell<History> = RefCell::default();
}

/// Runs `op` `count` times on the Visual selection of the current buffer and reselects the
/// result. Returns `false` when the buffer has no tree-sitter parser.
pub(crate) fn run(op: Op, count: usize, tree: impl FnOnce(&str, &str) -> Option<SelTree>) -> bool {
    use crate::runtime_rs::lsp::api;
    let buf = api::current_buf();
    let ft = match api::buf_option(buf, "filetype") {
        Ok(crate::script::Object::Str(ft)) => ft,
        _ => String::new(),
    };
    let lang = super::language::get_lang(&ft).unwrap_or(ft);
    let Ok(lines) = api::buf_lines(buf, 0, -1) else {
        return false;
    };
    // The buffer reader hands tree-sitter every line with its newline.
    let mut source = lines.join("\n");
    source.push('\n');
    let Some(tree) = tree(&lang, &source) else {
        return false;
    };
    let tick = api::int_of(
        "nvim_buf_get_changedtick",
        &[crate::script::Object::Int(buf)],
    )
    .unwrap_or(0);
    let mut range = editor::get_selection();
    HISTORY.with_borrow_mut(|hist| {
        for _ in 0..count {
            match tree.step(op, range, hist, (buf, tick)) {
                Some(next) => range = next,
                None => break,
            }
        }
    });
    if count != 0 {
        editor::visual_select(range);
    }
    true
}

mod editor {
    use super::Range4;
    use crate::runtime_rs::lsp::api::{self, int};
    use crate::script::Object;

    fn s(v: &str) -> Object {
        Object::Str(v.to_owned())
    }

    fn call(name: &str, args: Vec<Object>) -> Object {
        api::call_function(name, args).unwrap_or(Object::Nil)
    }

    fn pos(expr: &str) -> Vec<i64> {
        match call("getpos", vec![s(expr)]) {
            Object::Array(items) => items.iter().map(int).collect(),
            _ => vec![0; 4],
        }
    }

    fn line_len(lnum: i64) -> i64 {
        match call("getline", vec![Object::Int(lnum)]) {
            Object::Str(line) => line.len() as i64,
            _ => 0,
        }
    }

    fn to_usize(v: i64) -> usize {
        usize::try_from(v).unwrap_or(0)
    }

    /// `get_selection()`: the Visual area as an end-exclusive byte range.
    pub(super) fn get_selection() -> Range4 {
        let mut p1 = pos("v");
        let mut p2 = pos(".");
        if (p1[1], p1[2]) > (p2[1], p2[2]) {
            core::mem::swap(&mut p1, &mut p2);
        }
        if p2[2] == line_len(p2[1]) + 1 {
            p2[1] += 1;
            p2[2] = 0;
        } else {
            // End on the last byte of the character under the cursor.
            let p = Object::Array(p2.iter().map(|&v| Object::Int(v)).collect());
            let opts = Object::Dict(vec![("exclusive".to_owned(), Object::Bool(false))]);
            if let Object::Array(region) = call("getregionpos", vec![p.clone(), p, opts])
                && let Some(Object::Array(pair)) = region.last()
                && let Some(Object::Array(end)) = pair.get(1)
            {
                p2 = end.iter().map(int).collect();
            }
        }
        [
            to_usize(p1[1] - 1),
            to_usize(p1[2] - 1),
            to_usize(p2[1] - 1),
            to_usize(p2[2]),
        ]
    }

    /// `visual_select(range)`.
    pub(super) fn visual_select(range: Range4) {
        let [srow, scol, mut erow, mut ecol] = range.map(|v| v as i64);
        let (v, cur) = (pos("v"), pos("."));
        let other_end = (v[1], v[2]) > (cur[1], cur[2]);
        if ecol == 0 {
            erow -= 1;
            ecol = line_len(erow + 1) + 1;
        }
        if !matches!(call("visualmode", vec![]), Object::Str(m) if m == "v") {
            let _ = api::command("normal! v\x1b");
        }
        let mark = |name: &str, row: i64, col: i64| {
            let p = Object::Array(vec![
                Object::Int(0),
                Object::Int(row),
                Object::Int(col),
                Object::Int(0),
            ]);
            call("setpos", vec![s(name), p]);
        };
        mark("'<", srow + 1, scol + 1);
        mark("'>", erow + 1, ecol);
        let _ = api::command(if other_end {
            "normal! gvo"
        } else {
            "normal! gv"
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(chunk (call (args (num) (num))) (call (args)))` over two lines.
    fn tree() -> SelTree {
        let node = |id, range, parent, children: Vec<usize>| SelNode {
            id,
            range,
            parent,
            children,
        };
        SelTree {
            nodes: vec![
                node(1, [0, 0, 2, 0], None, vec![1, 4]),
                node(2, [0, 0, 0, 9], Some(0), vec![2]),
                node(3, [0, 3, 0, 9], Some(1), vec![3, 5]),
                node(4, [0, 4, 0, 5], Some(2), vec![]),
                node(5, [1, 0, 1, 5], Some(0), vec![6]),
                node(6, [0, 7, 0, 8], Some(2), vec![]),
                node(7, [1, 3, 1, 5], Some(4), vec![]),
            ],
        }
    }

    const KEY: (i64, i64) = (1, 1);

    fn step(t: &SelTree, op: Op, r: Range4, h: &mut History) -> Option<Range4> {
        t.step(op, r, h, KEY)
    }

    #[test]
    fn parent_grows_to_the_node_then_its_parent() {
        let t = tree();
        let mut h = History::default();
        // A selection that is no node's range selects the smallest node spanning it.
        assert_eq!(
            step(&t, Op::Parent, [0, 5, 0, 6], &mut h),
            Some([0, 3, 0, 9])
        );
        // A node's exact range grows to its parent.
        let r = step(&t, Op::Parent, [0, 4, 0, 5], &mut h).unwrap();
        assert_eq!(r, [0, 3, 0, 9]);
        let r = step(&t, Op::Parent, r, &mut h).unwrap();
        assert_eq!(r, [0, 0, 0, 9]);
        let r = step(&t, Op::Parent, r, &mut h).unwrap();
        assert_eq!(r, [0, 0, 2, 0]);
        assert_eq!(step(&t, Op::Parent, r, &mut h), None);
    }

    #[test]
    fn child_returns_along_the_parent_history() {
        let t = tree();
        let mut h = History::default();
        let mut r = [0, 7, 0, 8];
        for _ in 0..2 {
            r = step(&t, Op::Parent, r, &mut h).unwrap();
        }
        assert_eq!(r, [0, 0, 0, 9]);
        r = step(&t, Op::Child, r, &mut h).unwrap();
        assert_eq!(r, [0, 3, 0, 9]);
        // History brings back the second number, not the first child.
        r = step(&t, Op::Child, r, &mut h).unwrap();
        assert_eq!(r, [0, 7, 0, 8]);
        // Without history the first non-empty child is chosen.
        let mut fresh = History::default();
        assert_eq!(
            step(&t, Op::Child, [0, 3, 0, 9], &mut fresh),
            Some([0, 4, 0, 5])
        );
        // Another buffer state drops the history.
        let mut h2 = h.clone();
        assert_eq!(
            t.step(Op::Child, [0, 3, 0, 9], &mut h2, (1, 2)),
            Some([0, 4, 0, 5])
        );
    }

    #[test]
    fn siblings_and_grow() {
        let t = tree();
        let mut h = History::default();
        assert_eq!(step(&t, Op::Next, [0, 4, 0, 5], &mut h), Some([0, 7, 0, 8]));
        assert_eq!(step(&t, Op::Prev, [0, 7, 0, 8], &mut h), Some([0, 4, 0, 5]));
        assert_eq!(step(&t, Op::Prev, [0, 4, 0, 5], &mut h), None);
        assert_eq!(step(&t, Op::Next, [0, 0, 0, 9], &mut h), Some([1, 0, 1, 5]));
        assert_eq!(
            step(&t, Op::GrowNext, [0, 4, 0, 5], &mut h),
            Some([0, 4, 0, 8])
        );
        assert_eq!(
            step(&t, Op::GrowPrev, [0, 7, 0, 8], &mut h),
            Some([0, 4, 0, 8])
        );
    }

    #[test]
    fn outside_the_root_selects_the_root_for_parent_and_child_only() {
        let t = tree();
        let mut h = History::default();
        let outside = [0, 0, 3, 0];
        assert_eq!(step(&t, Op::Parent, outside, &mut h), Some([0, 0, 2, 0]));
        assert_eq!(step(&t, Op::Child, outside, &mut h), Some([0, 0, 2, 0]));
        assert_eq!(step(&t, Op::Next, outside, &mut h), None);
        assert_eq!(step(&t, Op::GrowPrev, outside, &mut h), None);
    }

    #[test]
    fn op_names() {
        for (name, op) in [
            ("parent", Op::Parent),
            ("child", Op::Child),
            ("next", Op::Next),
            ("prev", Op::Prev),
            ("grow_next", Op::GrowNext),
            ("grow_prev", Op::GrowPrev),
        ] {
            assert_eq!(Op::parse(name), Some(op));
        }
        assert_eq!(Op::parse("up"), None);
    }
}
