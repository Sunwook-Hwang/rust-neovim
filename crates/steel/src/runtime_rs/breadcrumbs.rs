//! Native document-symbol indexing and breadcrumb rendering.

use std::fmt::Write as _;
use std::rc::Rc;

use steel::SteelVal;
use steel::rvals::{Custom, FromSteelVal, IntoSteelVal};
use steel::steel_vm::builtin::BuiltInModule;
use steel::steel_vm::register_fn::RegisterFn;

use super::lsp::position::utf_index_lax;
use super::lsp::{OffsetEncoding, api};
use super::uv::steel::{Result, absent, field, integer, invalid};

fn escape(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '%' => escaped.push_str("%%"),
            ch if ch.is_ascii_control() => escaped.push(' '),
            ch => escaped.push(ch),
        }
    }
    escaped
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Position {
    line: u32,
    character: u32,
}

struct Symbol {
    name: String,
    start: Position,
    end: Position,
    prefix_end: Position,
    selection_line: u32,
    children: Vec<Symbol>,
}

#[derive(Clone)]
struct BreadcrumbIndex(Rc<Vec<Symbol>>);
impl Custom for BreadcrumbIndex {}

fn required<'a>(value: &'a SteelVal, key: &str) -> Result<&'a SteelVal> {
    field(value, key)?.ok_or_else(|| invalid(format!("missing symbol {key}")))
}

fn position(value: &SteelVal) -> Result<Position> {
    Ok(Position {
        line: integer(required(value, "line")?)?,
        character: integer(required(value, "character")?)?,
    })
}

fn index_symbols(value: &SteelVal, file: &str) -> Result<Vec<Symbol>> {
    if absent(value) {
        return Ok(Vec::new());
    }
    if let SteelVal::MutableVector(items) = value {
        return items.borrow(|items| parse_symbols(items.iter(), file));
    }
    match value {
        SteelVal::ListV(items) => parse_symbols(items.iter(), file),
        SteelVal::VectorV(items) => parse_symbols(items.iter(), file),
        _ => Err(invalid("expected document symbols")),
    }
}

fn parse_symbols<'a>(
    mut items: impl Iterator<Item = &'a SteelVal>,
    file: &str,
) -> Result<Vec<Symbol>> {
    let mut nodes = Vec::new();
    let first = items.next();
    let flat = first
        .map(|node| field(node, "location"))
        .transpose()?
        .flatten()
        .is_some_and(|value| !absent(value));
    for value in first.into_iter().chain(items) {
        let location = field(value, "location")?.filter(|value| !absent(value));
        if let Some(location) = location {
            let uri = String::from_steelval(required(location, "uri")?)?;
            if super::lsp::client::uri_to_fname(&uri) != file {
                continue;
            }
        }
        let range = match field(value, "range")? {
            Some(range) => range,
            None => required(
                location.ok_or_else(|| invalid("missing symbol range"))?,
                "range",
            )?,
        };
        let start = position(required(range, "start")?)?;
        let end = position(required(range, "end")?)?;
        let selection = field(value, "selectionRange")?
            .or(field(value, "selection")?)
            .unwrap_or(range);
        nodes.push(Symbol {
            name: String::from_steelval(required(value, "name")?)?,
            start,
            end,
            prefix_end: end,
            selection_line: integer(required(required(selection, "start")?, "line")?)?,
            children: field(value, "children")?
                .map(|children| index_symbols(children, file))
                .transpose()?
                .unwrap_or_default(),
        });
    }
    super::lsp::completion::lua_sort(&mut nodes, &|a, b| {
        a.start < b.start || (a.start == b.start && a.end > b.end)
    });
    if flat {
        nodes = nest_symbols(nodes);
    }
    set_prefix_ends(&mut nodes);
    Ok(nodes)
}

fn nest_symbols(nodes: Vec<Symbol>) -> Vec<Symbol> {
    let mut roots = Vec::new();
    let mut stack: Vec<Symbol> = Vec::new();
    fn finish(stack: &mut Vec<Symbol>, roots: &mut Vec<Symbol>) {
        let node = stack.pop().expect("active ancestor");
        let siblings = stack
            .last_mut()
            .map_or(roots, |parent| &mut parent.children);
        siblings.push(node);
    }
    for node in nodes {
        while stack.last().is_some_and(|parent| {
            !(parent.start <= node.start
                && node.start < parent.end
                && node.end <= parent.end
                && (parent.start < node.start || node.end < parent.end))
        }) {
            finish(&mut stack, &mut roots);
        }
        stack.push(node);
    }
    while !stack.is_empty() {
        finish(&mut stack, &mut roots);
    }
    roots
}

fn set_prefix_ends(nodes: &mut [Symbol]) {
    let mut furthest = None;
    for node in nodes {
        node.prefix_end = furthest.map_or(node.end, |p: Position| p.max(node.end));
        furthest = Some(node.prefix_end);
        set_prefix_ends(&mut node.children);
    }
}

fn render_symbols(mut nodes: &[Symbol], cursor: Position, click: &str) -> String {
    let mut out = String::new();
    loop {
        let first = nodes.partition_point(|symbol| symbol.prefix_end <= cursor);
        let last = nodes.partition_point(|symbol| symbol.start <= cursor);
        if first >= last {
            break;
        }
        let Some(node) = nodes[first..last]
            .iter()
            .rev()
            .find(|symbol| cursor < symbol.end)
        else {
            break;
        };
        let _ = write!(
            out,
            " > %{}@{click}@{}%X",
            u64::from(node.selection_line) + 1,
            escape(&node.name)
        );
        nodes = &node.children;
    }
    out
}

fn breadcrumb_index(value: SteelVal, file: String) -> Result<SteelVal> {
    BreadcrumbIndex(Rc::new(index_symbols(&value, &file)?)).into_steelval()
}

fn breadcrumb_render(
    index: BreadcrumbIndex,
    buf: i64,
    row: u32,
    col: usize,
    enc: String,
    click: String,
) -> Result<SteelVal> {
    let row = row
        .checked_sub(1)
        .ok_or_else(|| invalid("expected a one-based cursor row"))?;
    let enc = OffsetEncoding::from_name(&enc).ok_or_else(|| invalid("invalid offset encoding"))?;
    let lines = api::buf_lines(buf, row.into(), i64::from(row) + 1).map_err(invalid)?;
    let bytes = lines.first().map_or(&[][..], |line| line.as_bytes());
    let character = utf_index_lax(bytes, enc, col) as u32;
    Ok(render_symbols(
        &index.0,
        Position {
            line: row,
            character,
        },
        &click,
    )
    .into())
}

pub(crate) fn module() -> BuiltInModule {
    let mut m = BuiltInModule::new("rvim/breadcrumbs");
    m.register_fn("breadcrumb-index", breadcrumb_index);
    m.register_fn("breadcrumb-render", breadcrumb_render);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_overlapping_symbols_and_honors_the_prefix_end_cutoff() {
        let pos = |character| Position { line: 0, character };
        let nodes = [
            Symbol {
                name: "outer".into(),
                start: pos(0),
                end: pos(10),
                prefix_end: pos(10),
                selection_line: 2,
                children: vec![],
            },
            Symbol {
                name: "later%\n".into(),
                start: pos(3),
                end: pos(5),
                prefix_end: pos(10),
                selection_line: 8,
                children: vec![],
            },
        ];
        assert_eq!(
            render_symbols(&nodes, pos(4), "Jump"),
            " > %9@Jump@later%% %X"
        );
        assert_eq!(render_symbols(&nodes, pos(5), "Jump"), " > %3@Jump@outer%X");
        assert_eq!(render_symbols(&nodes, pos(10), "Jump"), "");
    }
}
