#!/usr/bin/env python3
"""Classify every `unsafe` in crates/*/src by the reason it is there.

Counts agree with tests/unsafe_ratchet_guard.py, whose scanner this reuses: blocks include macro and test
code, `unsafe fn` and raw-deref safe fns leave test code out. The scan is textual: no type inference beyond
the declarations described under "types".

Usage:
  python3 scripts/unsafe_classify.py                  one JSON line per item on stdout
  python3 scripts/unsafe_classify.py --report         rewrite the generated part of docs/unsafe-classification.md
  python3 scripts/unsafe_classify.py --sample 150     a fixed-seed sample of blocks, for checking by hand

JSON keys: file, line, crate, fn (innermost enclosing), kind (block | unsafe_fn | unsafe_impl |
raw_deref_safe_fn), primary, classes, callees (internal unsafe fns called), external (foreign functions
called), lines (length of the body), test, macro.

An item gets every class whose rule matches its body; the primary class is the first in this order:
  ffi_export      the enclosing fn is `#[no_mangle]` under a C name, or is a macro that makes such fns.
                  `reovim_*` names are links between our own crates, hidden from the binary: not exports.
  ffi_external    calls a foreign function that this workspace does not define (LuaJIT, libuv, tree-sitter,
                  libc, win32), a lua_*/luaL_* binding or a raw mlua entry point; or sits in an `extern "C"`
                  fn that is a callback of one (it takes a lua_State, or it is named in the arguments of a
                  foreign call and does not take the `argv` of our own event queue). libc's mem*/str* are left out: they are raw_text.
  entity_offset   byte offsets into a window, buffer, tab page or frame block: `FieldOffset`, an upper-case
                  constant of `win::`/`buf::`/`tab::`/`frame::`, `.byte_add(`, `.byte_sub(`, `field_ptr(`,
                  or `.add(CONST).cast`.
  typval          dereferences a pointer to a Vimscript value (`Value`, `typval_T`, `Tv`, `Callback`, `Partial`)
                  or reads a value union (`.vval`, `.v_string`...).
  raw_collection  dereferences a hand-made container: list, dict, hash table, garray, queue, map, stack.
  raw_text        `CStr::from_ptr`, strlen/memcpy-style calls, xmalloc/xfree, slices made from byte pointers, or a
                  dereference or `add`/`offset` step of a `*u8`/`*c_char`.
  global_cell     `globals_retired::`, `SyncCell`, or a pointer to an upper-case static.
  entity_ref      makes a typed reference out of a raw entity pointer (`LiveWindow::from_raw`,
                  `BufferRef::from_raw_unchecked`, `host::curwin_live`...), or dereferences one.
  raw_struct      dereferences a pointer to any other Rust type, or takes one back with `Box::from_raw`: a borrow
                  (`&T`, `&mut T`) or an owner would do. Also `(*p).field` with an unknown pointee, and any other
                  dereference with an unknown pointee when nothing else in the body explains the `unsafe`.
  internal_call   none of the above, and it calls an `unsafe fn` of ours or an `extern` link between our crates. When
                  no call resolves to one (macro-made or re-exported names), the first unresolved call is taken.
  other           none of the above.

Types. A dereferenced operand is `*p`, `(*p)`, or `p` before `.read()`, `.add()`, `.as_ref()` and the like.
Its pointee is taken from the enclosing fn's parameters and `let` annotations, from a field of that name
in the same file, from the return type of the called fn, or from the `.cast::<T>()` just before it.
"""
from __future__ import annotations

import argparse
import bisect
import collections
import functools
import json
import random
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
import unsafe_ratchet_guard as guard  # noqa: E402

guard.mask_non_code = functools.cache(guard.mask_non_code)  # the guard and this script mask the same files

DOC = ROOT / "docs/unsafe-classification.md"
BEGIN, END = "<!-- GENERATED:BEGIN scripts/unsafe_classify.py --report -->", "<!-- GENERATED:END -->"
CLASSES = (
    "ffi_export", "ffi_external", "entity_offset", "typval", "raw_collection", "raw_text",
    "global_cell", "entity_ref", "raw_struct", "internal_call", "other",
)
TYPVAL = set("Value typval_T TypVal Typval Tv Callback Partial Blob".split())
COLLECTION = set(
    "List Dict DictItem GArray HashTable HashItem Queue HashStack ListStack Map MapBlock Set "
    "NativeVec Stack Arena UiArena garray_T list_T dict_T hashtab_T".split()
)
TEXT = {"u8", "c_char", "i8"}
ENTITY = set("Window Buffer Tabpage Frame WinT BufT TabT RawFrame win_T buf_T tabpage_T frame_T".split())

FN_RE = re.compile(r"\bfn\s+(\$?\w+)")
IMPL_RE = re.compile(r"\bunsafe\s+impl\b[^{;]*")
MACRO_RE = re.compile(r"\bmacro_rules!\s*(\w+)\s*(?=[{(])")
FOREIGN_RE = re.compile(r"\bextern\s*(?:\"[^\"]*\"\s*)?\{")
CALL_RE = re.compile(r"(\.\s*)?(?<![\w!$])((?:\w+::)*)(\w+)\s*(?:::<[^()]*?>)?\(")
PTR_DECL_RE = re.compile(r"\b(\w+)\s*:\s*(?:Option<\s*)?(?:&(?:'\w+\s+)?(?:mut\s+)?)?(?:NonNull<|\*(?:mut|const)\s+)(?:\w+::)*(\w+)")
RETURN_RE = re.compile(r"->\s*\*(?:mut|const)\s+(?:\w+::)*(\w+)")
OPERAND = r"(?:\w+\s*\.\s*|\w+::)*(\w+)(\()?"
STEP = "read|write|read_unaligned|write_unaligned|add|sub|offset|offset_from|as_ref|as_mut|copy_from|write_bytes|replace|wrapping_add"
DEREF_RES = (
    re.compile(r"(?:^|[=(,{&;!|<>+\-\[]|\b(?:return|if|match|in|mut|as)\b)\s*\*\s*\(?\s*" + OPERAND),
    re.compile(r"\(\s*\*\s*" + OPERAND),
    re.compile(r"(?<![\w.])" + OPERAND + r"(?:\))?(?:\s*\.\s*cast_(?:mut|const)\(\))?\s*\.\s*(?:" + STEP + r")\("),
)
CAST = r"\.\s*cast::<(?:\*(?:mut|const)\s*)?\[?(?:\w+::)*(\w+)[^()]*>\(\)"
CAST_RES = (re.compile(CAST + r"\s*\)?\s*\.\s*(?:" + STEP + r")\("), re.compile(r"\*\s*\(?[\w.:]+(?:\(\))?" + CAST))
TUPLE_RE = re.compile(r"\bstruct\s+\w+(?:<[^>]*>)?\s*\(\s*(?:pub(?:\([^)]*\))?\s+)?(?:NonNull<|\*(?:mut|const)\s+)(?:\w+::)*(\w+)")
NOT_OURS = set("ptr slice CStr CString mem Vec Box String NonNull Some Ok Err process Cell RefCell Option str char Rc Arc size_of cfg null null_mut transmute zeroed drop".split())
ENTITY_OFFSET_RE = re.compile(r"\.add\((?:self\.)?offset\)|\.\s*add\((?:\w+::)*[A-Z][A-Z0-9_]+\)\s*\.\s*cast|\bFieldOffset\b|\b(?:win|buf|tab|frame)::[A-Z][A-Z0-9_]+\b|\.byte_(?:add|sub|offset)\((?!event::|proc::)|\bfield_ptr\w*\(|\b(?:WIN|BUF|TAB|FRAME)_[A-Z_]*OFFSET\b")
TYPVAL_RE = re.compile(r"\.\s*(?:vval|v_string|v_number|v_list|v_dict|v_float|v_partial|v_blob)\b|\btv_(?:clear|copy|free)\w*\(")
COLLECTION_RE = re.compile(r"\.\s*(?:lv_first|li_next|dv_hashtab|ht_array|ga_data|hi_key|di_tv)\b|\bgarray::\w+\(|\b\w*(?:ga_(?:init|grow|free|clear|append|concat)|multiqueue_|hash_(?:find|add|remove))\w*\(|\(\*\w+\)\s*\.\s*(?:next|prev)\b|\bqueue::\w+\(")
TEXT_RE = re.compile(
    r"\bCStr::from_ptr\b|\bcstr\w*\(|\b(?:strlen|strcmp|strncmp|strcpy|strncpy|strcat|strchr|strrchr|strstr|"
    r"memcpy|memmove|memset|memcmp|memchr|strcasecmp|strncasecmp|strtol)\s*\(|"
    r"\bCString::from_raw\b"
)
ALLOC_RE = re.compile(
    r"\b(?:reovim_)?x(?:malloc|free|calloc|realloc|strdup|memdup|strnsave|mallocz|memdupz|strndup)\w*\s*\("
)
GLOBAL_RE = re.compile(r"\bglobals_retired::|\b(?:IObuff|NameBuff)\b|\*\s*(?:\w+::)*globals::|\bp_\w+\s*\.\s*get\(\)|\boption_variable\(|\bSyncCell\b|(?:&raw\s+(?:mut|const)\s+|addr_of(?:_mut)?!\(\s*|\*\s*)(?:\w+::)*[A-Z][A-Z0-9_]{2,}\b(?!::)|(?<!:)\b[A-Z][A-Z0-9_]{2,}\s*\.\s*(?:get|as_ptr|as_mut_ptr|with)\(")
ENTITY_REF_RE = re.compile(
    r"\b(?:Live)?(?:Buffer|Window|Tabpage|Tab|Frame)(?:Ref)?(?:Mut)?::(?:from_\w+|new\w*)\(|\bLiveRef(?:Mut)?\b|"
    r"\bhost::cur\w+_live\w*\(|\.\s*as_live\w*\(|\b(?:LiveBuf|LiveWin|LiveTab)\w*::\w+\("
)
LUA_RE = re.compile(r"\b(?:lua_\w+|luaL_\w+|luaopen_\w+|exec_raw\w*|from_raw_state|get_or_init_from_ptr|create_c_function)\s*\(")
STRING_CALLS = set("strlen strcmp strncmp strcpy strncpy strcat strchr strrchr strstr memcpy memmove memset memcmp memchr strcasecmp strncasecmp strtol strtoul malloc free calloc realloc".split())
SLICE_RE = re.compile(r"\bfrom_raw_parts(?:_mut)?(?:::<(\w+)>)?\(\s*" + OPERAND)
KEYWORDS = set("if match while for return fn in as let move loop unsafe Some Ok Err None".split())


class Fn:
    __slots__ = ("file", "crate", "name", "start", "body", "end", "unsafe", "exported", "extern", "sig", "method", "line", "types")


class Source:
    """One file: masked code, its functions, macros and test spans."""

    def __init__(self, path: str, crate: str, text: str, test_file: bool = False):
        self.path, self.crate, self.text, self.test_file = path, crate, text, test_file
        self.code = code = guard.mask_non_code(text)
        self.newlines = [m.start() for m in re.finditer("\n", text)]
        self.tests = [(0, len(code))] if test_file else guard.test_only_spans(code)
        self.foreign = [(m.end(), guard.item_end(code, m.end() - 1)) for m in FOREIGN_RE.finditer(code)]
        self.macros = [(m.end(), guard.item_end(code, m.end()), m.group(1)) for m in MACRO_RE.finditer(code)]
        self.fields: dict[str, str] = {}
        for m in PTR_DECL_RE.finditer(code):
            self.fields.setdefault(m.group(1), m.group(2))
        tuples = {m.group(1) for m in TUPLE_RE.finditer(code)}
        if len(tuples) == 1:
            self.fields["0"] = tuples.pop()
        self.fns = [self.function(m) for m in FN_RE.finditer(code) if not inside(self.foreign, m.start())]

    def line(self, pos: int) -> int:
        return bisect.bisect_left(self.newlines, pos) + 1

    def function(self, m: re.Match) -> Fn:
        code, f = self.code, Fn()
        f.file, f.crate, f.name, f.start, f.line = self.path, self.crate, m.group(1), m.start(), self.line(m.start())
        f.end = guard.item_end(code, m.end())
        opened = next((b for b in re.compile(r"[{;]").finditer(code, m.end(), f.end) if b.group() == "{" or b.end() == f.end), None)
        f.body = opened.start() if opened and opened.group() == "{" else f.end
        f.sig = code[m.start():f.body]
        head_from = max(code.rfind(c, 0, m.start()) for c in ";}{")
        head = code[head_from + 1:m.start()]
        attrs = self.text[head_from + 1:m.start()]
        f.unsafe = bool(re.search(r"\bunsafe\s+(?:extern\s*(?:(?:\"[^\"]*\"|\$\w+)\s*)?)?$", head))
        f.extern = bool(re.search(r"\bextern\b", head))
        f.exported = "no_mangle" in attrs and not f.name.startswith("reovim_")
        f.method = bool(re.match(r"[^)]*?\bself\b", f.sig))
        f.types = None
        return f

    def enclosing(self, pos: int) -> Fn | None:
        return max((f for f in self.fns if f.body <= pos < f.end), key=lambda f: f.start, default=None)


def inside(spans, pos: int) -> bool:
    return any(s[0] <= pos < s[1] for s in spans)


class Workspace:
    def __init__(self, sources: list[Source]):
        self.sources = sources
        self.by_name: dict[str, list[Fn]] = collections.defaultdict(list)
        for s in sources:
            for f in s.fns:
                self.by_name[f.name].append(f)
        self.unsafe_names = {name for name, fns in self.by_name.items() if any(f.unsafe for f in fns)}
        self.links: set[str] = set()
        self.external: set[str] = set()
        safe_links = set()
        for s in sources:
            for a, b in s.foreign:
                for m in re.finditer(r"(\bsafe\s+)?\bfn\s+(\w+)", s.code[a:b]):
                    name = m.group(2)
                    ours = name.startswith("reovim_") or name in self.by_name or "upcalls" in s.path
                    (safe_links if ours and m.group(1) else self.links if ours else self.external).add(name)
        self.links -= safe_links
        self.external -= STRING_CALLS
        self.returns = {}
        for name, fns in self.by_name.items():
            kinds = {m.group(1) if (m := RETURN_RE.search(f.sig)) else None for f in fns}
            if len(kinds) == 1 and None not in kinds:
                self.returns[name] = kinds.pop()
        self.callbacks = self.find_callbacks()

    def find_callbacks(self) -> set[tuple[str, str]]:
        """`extern "C"` fns that take a lua_State or are named in the arguments of a foreign call."""
        found = set()
        called = re.compile(r"\b(" + "|".join(sorted(self.external)) + r")\s*\(") if self.external else None
        for s in self.sources:
            candidates = [f for f in s.fns if f.extern and not f.exported and not f.name.startswith("reovim_")]
            if not candidates:
                continue
            foreign = bool(called and called.search(s.code)) or bool(LUA_RE.search(s.code))
            passed = {w for m in called.finditer(s.code) for w in re.findall(r"\w+", s.code[m.end():guard.item_end(s.code, m.end() - 1)])} if foreign and called else set()
            for f in candidates:
                by_name = f.name in passed
                if re.search(r"\blua_State\b|\bLuaState\b", f.sig) or (foreign and by_name and not re.search(r"\*mut\s+\*mut\s+c_void", f.sig)):
                    found.add((s.path, f.name))
        return found

    def resolve(self, source: Source, qualifier: str, name: str, method: bool) -> Fn | None:
        """The function of ours a call names, when the text decides it."""
        if name not in self.unsafe_names:
            return next(iter(self.by_name.get(name, ())), None)
        fns = [f for f in self.by_name[name] if f.method == method or (qualifier and f.method)]
        if not fns:
            return None
        if method:  # the receiver's type is unknown: only a name that is always unsafe counts
            return fns[0] if all(f.unsafe for f in fns) and not re.fullmatch(STEP + "|cast|as_ptr|as_mut_ptr|get|set|len|is_null|push|load|store|from|next|close|free|exit", name) else None
        module = qualifier.rstrip(":").split("::")[-1] if qualifier else ""
        if module in ("ptr", "slice", "CStr", "mem", "Vec", "Box", "String"):
            return None

        def rank(f: Fn):
            in_module = module and (Path(f.file).stem == module or f"/{module}/" in f.file)
            same_file = f.file == source.path
            return (not in_module, not same_file) if module not in ("", "Self", "self", "super", "crate") else (not same_file,), f.crate != source.crate, not f.unsafe, f.file
        return min(fns, key=rank)

    def classify(self, source: Source, body: str, fn: Fn | None, in_macro: str = "") -> dict:
        classes, callees, external, maybe = set(), set(), set(), []
        types = {}
        if fn:
            if fn.types is None:
                fn.types = {m.group(1): m.group(2) for m in PTR_DECL_RE.finditer(source.code, fn.start, fn.end)}
            types = fn.types
        if fn and fn.exported:
            classes.add("ffi_export")
        if fn and (source.path, fn.name) in self.callbacks:
            classes.add("ffi_external")
        for dot, qualifier, name in CALL_RE.findall(body):
            if name in KEYWORDS:
                continue
            if not dot and (name in self.external or qualifier.endswith(("libc::", "libc_ext::"))) and name not in STRING_CALLS:
                external.add(name)
            elif not dot and name in self.links:
                callees.add(name)
            elif (target := self.resolve(source, qualifier, name, bool(dot))) and target.unsafe:
                callees.add(name)
            elif not dot and re.match(r"[a-z]", name) and not NOT_OURS & {name, *qualifier.split("::")}:
                maybe.append((target is not None, name))
        external.update(m.group()[:-1].strip() for m in LUA_RE.finditer(body))
        external -= callees
        if external:
            classes.add("ffi_external")
        for name, rule in (("entity_offset", ENTITY_OFFSET_RE), ("typval", TYPVAL_RE), ("raw_collection", COLLECTION_RE),
                           ("raw_text", TEXT_RE), ("global_cell", GLOBAL_RE), ("entity_ref", ENTITY_REF_RE)):
            if rule.search(body):
                classes.add(name)

        def pointee(name: str, call: str) -> str | None:
            return self.returns.get(name) if call else types.get(name) or source.fields.get(name)
        operands = {(m.group(1), m.group(2) or "") for rule in DEREF_RES for m in rule.finditer(body)}
        operands = {o for o in operands if not re.search(r"\b" + re.escape(o[0]) + r"\s*(?:\(\))?\s*\.\s*cast::", body)}
        found = {pointee(*o) for o in operands}
        fields = {m.groups() for m in re.finditer(r"\(\s*\*\s*" + OPERAND + r"[^()]*\)?\s*\)\s*\.", body)}
        if any(pointee(n, c or "") is None for n, c in fields) or re.search(r"\(\s*\*[^;{}]*\)\s*\.\s*cast::<(?!\w*c_void)[^()]*>\(\)\s*\)\s*\.", body):
            found.add("unknown")
        found |= {m.group(1) or pointee(m.group(2), m.group(3) or "") for m in SLICE_RE.finditer(body)}
        found |= {m.group(1) for rule in CAST_RES for m in rule.finditer(body)}
        if re.search(r"\bBox::from_raw\(", body):
            found.add("Box")
        if ALLOC_RE.search(body) and not classes - {"raw_text"} and found <= {None, "c_void", "Box"} | TEXT:
            classes.add("raw_text")
        elif ALLOC_RE.search(body) and not classes and not found - {None, "c_void"}:
            classes.add("raw_struct")
        for kind in found - {None, "c_void", "T"}:
            classes.add("typval" if kind in TYPVAL else "raw_collection" if kind in COLLECTION else "raw_text" if kind in TEXT
                        else "entity_ref" if kind in ENTITY else "raw_struct")
        if not classes and not callees:
            if operands or SLICE_RE.search(body) or CAST_RES[1].search(body):
                classes.add("raw_struct")
            elif maybe:
                callees.add(min(maybe)[1])
        if callees and not classes:
            classes.add("internal_call")
        ordered = [c for c in CLASSES if c in classes] or ["other"]
        return {"primary": ordered[0], "classes": ordered, "callees": sorted(callees), "external": sorted(external)}


def block_positions(text: str) -> list[int]:
    """Where the ratchet guard counts a block."""
    found, offset = [], 0
    for line in text.splitlines(keepends=True):
        found += [offset + m.start() for m in guard.UNSAFE_BLOCK_RE.finditer(guard.strip_line_comment(line))]
        offset += len(line)
    return found


@functools.cache
def load(root: Path) -> tuple[list[Source], dict[str, dict[Path, str]]]:
    sources, texts_of = [], {}
    for crate in sorted((root / "crates").iterdir()):
        if not (crate / "src").is_dir():
            continue
        texts = {f: f.read_text(encoding="utf-8", errors="ignore") for f in sorted((crate / "src").rglob("*.rs"))}
        test_files = guard.test_only_files(texts)
        texts_of[crate.name] = {f: t for f, t in texts.items() if f not in test_files}
        sources += [Source(f.relative_to(root).as_posix(), crate.name, t, f in test_files) for f, t in texts.items()]
    return sources, texts_of


def scan(root: Path) -> list[dict]:
    sources, texts_of = load(root)
    work, items = Workspace(sources), []

    def add(s: Source, kind: str, pos: int, body: str, fn: Fn | None):
        macro = next((n for a, b, n in s.macros if a <= pos < b), "")
        items.append({"file": s.path, "line": s.line(pos), "crate": s.crate, "fn": fn.name if fn else "", "kind": kind,
                      **work.classify(s, body, fn), "lines": body.strip().count("\n") + 1,
                      "test": inside(s.tests, pos), "macro": macro})
    for s in sources:
        for pos in block_positions(s.text):
            opened = s.text.index("{", pos)
            add(s, "block", pos, s.code[opened + 1:guard.item_end(s.code, opened) - 1], s.enclosing(pos))
        for m in IMPL_RE.finditer(s.code):
            add(s, "unsafe_impl", m.start(), m.group(), None)
            if re.search(r"\b(?:Send|Sync)\b", m.group()):
                items[-1].update(primary="global_cell", classes=["global_cell"])
        for m in guard.UNSAFE_FN_RE.finditer(s.code):
            if inside(s.tests, m.start()):
                continue
            fn = next((f for f in s.fns if f.start >= m.start()), None)
            add(s, "unsafe_fn", m.start(), s.code[fn.body + 1:fn.end - 1] if fn else "", fn)
    by_path = {s.path: s for s in sources}
    for t in texts_of.values():
        for path, line, name in guard.raw_deref_safe_fns(t):
            s = by_path[path.relative_to(root).as_posix()]
            fn = next((f for f in s.fns if f.name == name and f.line >= line), None) or next((f for f in s.fns if f.name == name), None)
            pos = s.newlines[line - 2] + 1 if line > 1 else 0
            add(s, "raw_deref_safe_fn", pos, s.code[fn.body + 1:fn.end - 1] if fn else "", fn)
            items[-1]["fn"] = name
    return items


def check_totals(root: Path, items: list[dict]) -> None:
    """The ratchet guard counts by its own rules: both must see the same blocks and functions."""
    counted = guard.scan_workspace(root)
    for kind, metric in (("block", "unsafe_blocks"), ("unsafe_fn", "unsafe_fn")):
        ours, theirs = sum(i["kind"] == kind for i in items), sum(c[metric] for c in counted.values())
        assert ours == theirs, f"{kind}: classifier {ours}, ratchet guard {theirs}"


LANES = (  # first match wins; "none" is work that no Stage 3 lane covers
    ("s3-tab", r"core/src/value/window/(?:frame|tabpage)"),
    ("s3-win", r"core/src/value/window|state/src/typed_refs"),
    ("s3-buf", r"core/src/.*buffer|storage/src/.*buffer|command/src/.*buffer"),
    ("s3-opt", r"/options?\b|/options?_|crates/options/|globals"),
    ("s3-feat", r"substitute|quickfix|crates/features/src/(?!completion)"),
    ("s3-safefn", r"crates/features/src/completion|crates/command/"),
    ("s3-expr", r"crates/expr/"),
    ("s3-stor", r"crates/storage/"),
    ("s3-ui", r"crates/ui/|crates/display/|screen"),
)
UNITS = {
    "ffi_export": "none: legitimate boundary", "ffi_external": "none: legitimate boundary",
    "entity_offset": "U4.1, U4.2 (window), U5.2, U5.3 (buffer), U3.3 (tab page), U2.3 (frame)",
    "global_cell": "U6.2 to U6.7", "entity_ref": "U2.2, U3.2, U4.3, U4.4, U5.1, U5.4",
    "raw_collection": "no unit yet (U6.3 and U6.4 take the handle maps and exception lists only)",
    "typval": "no unit yet", "raw_text": "no unit yet", "raw_struct": "no unit yet",
    "internal_call": "no unit yet: goes when the callee becomes safe", "other": "no unit yet",
}
BOUNDARY = ("ffi_export", "ffi_external")


def lane(path: str) -> str:
    return next((name for name, rule in LANES if re.search(rule, path)), "none")


def table(head: list[str], rows: list[list]) -> list[str]:
    return ["| " + " | ".join(map(str, r)) + " |" for r in [head, ["---"] * len(head), *rows]] + [""]


def unused_exports(root: Path) -> tuple[list[str], list[str]]:
    """Exported C names, and those no code of ours names outside their definition and the tests."""
    sources, _ = load(root)
    names = {f.name for s in sources for f in s.fns if f.exported and not f.name.startswith("$")}
    seen: collections.Counter = collections.Counter()
    for s in sources:
        for m in re.finditer(r"(\bfn\s+)?\b(\w+)\b", s.code):
            if m.group(2) in names and not m.group(1) and not inside(s.tests, m.start()):
                seen[m.group(2)] += 1
    for f in sorted((root / "runtime").rglob("*.lua")):
        seen.update(w for w in re.findall(r"\bC\.(\w+)", f.read_text(errors="ignore")) if w in names)
    return sorted(names), sorted(names - set(seen))


def report(root: Path, items: list[dict]) -> str:
    blocks = [i for i in items if i["kind"] == "block"]
    crates, out = sorted({i["crate"] for i in items}), []
    count = collections.Counter((i["primary"], i["crate"]) for i in blocks)
    total = collections.Counter(i["primary"] for i in blocks)
    any_class = collections.Counter(c for i in blocks for c in i["classes"])
    used = [c for c in crates if any(count[k, c] for k in CLASSES)]
    boundary = sum(total[k] for k in BOUNDARY)
    own = len(blocks) - boundary - total["internal_call"]
    staged = sum(total[k] for k in ("entity_offset", "global_cell", "entity_ref"))
    sizes = sorted(i["lines"] for i in blocks) or [0]
    macros = {(i["file"], i["macro"]) for i in items if i["macro"]}
    allows = sum(len(re.findall(r"#!?\[allow\(", s.code)) for s in load(root)[0] if not s.test_file)
    out += ["## What v0.5.0 completion means in numbers", "",
            f"- {boundary} of {len(blocks)} blocks have a boundary class as their primary class; {len(blocks) - boundary} are internal and have to go.",
            f"- {total['internal_call']} internal blocks only call another `unsafe fn` of ours: they go when the callee becomes safe.",
            f"- {own} blocks have raw access of their own. {staged} of them (`entity_offset`, `global_cell`, `entity_ref`) belong to a "
            f"Stage 3 unit; {own - staged} (raw text, raw struct pointers, containers, Vimscript values, other) belong to none.", "",
            "## Shape of the blocks", "",
            "Merging blocks or hiding them in macros lowers the counters but raises these.", "",
            f"- Lines per block: median {sizes[len(sizes) // 2]}, 95th percentile {sizes[len(sizes) * 95 // 100]}, longest {sizes[-1]}; "
            f"{sum(sizes)} lines inside blocks in all.",
            f"- Macros that hold `unsafe`: {len(macros)}. `#[allow(...)]` outside test files: {allows}.", ""]
    out += ["## Blocks by primary class and crate", ""]
    out += table(["class", *used, "total"], [[k, *(count[k, c] for c in used), total[k]] for k in CLASSES]
                 + [["total", *(sum(count[k, c] for k in CLASSES) for c in used), len(blocks)]])
    out += ["## Other kinds by primary class", ""]
    kinds = ["unsafe_fn", "raw_deref_safe_fn", "unsafe_impl"]
    by_kind = collections.Counter((i["kind"], i["primary"]) for i in items)
    out += table(["class", *kinds], [[k, *(by_kind[n, k] for n in kinds)] for k in CLASSES]
                 + [["total", *(sum(by_kind[n, k] for k in CLASSES) for n in kinds)]])

    edge = [i for i in blocks if i["primary"] in BOUNDARY]
    pure = [i for i in edge if set(i["classes"]) <= set(BOUNDARY)]
    foreign = {n for i in blocks for n in i["external"]}
    exports, unused = unused_exports(root)
    out += ["## Boundary", "", f"- Boundary blocks today: {len(edge)} of {len(blocks)}; {len(blocks) - len(edge)} are internal.",
            f"- Of those, {len(pure)} do boundary work only and {len(edge) - len(pure)} also do internal raw access.",
            f"- {sum(i['lines'] <= 2 for i in edge)} are 1 or 2 lines long; {sum(i['lines'] > 10 for i in edge)} are over 10 lines.",
            f"- Distinct foreign functions called: {len(foreign)}.",
            f"- Exported C functions written out in source: {len(exports)}. Named nowhere else in crates/ or in runtime Lua: {len(unused)}: "
            + ", ".join(f"`{n}`" for n in unused) + ".", ""]
    out += ["## What removes each class", ""]
    out += table(["class", "primary", "in any class", "Stage 3 unit", "remains as boundary"],
                 [[k, total[k], any_class[k], UNITS[k], total[k] if k in BOUNDARY else 0] for k in CLASSES])

    inner = [i for i in blocks if i["primary"] not in BOUNDARY]
    groups = collections.defaultdict(list)
    for i in inner:
        if i["primary"] != "internal_call":
            groups[lane(i["file"]), i["crate"], i["primary"]].append(i)
    out += ["## Work items by blocks removed", "",
            "One item is one class in one crate and lane. `internal_call` blocks are left out: they follow their callee.", ""]
    ranked = sorted(groups.items(), key=lambda g: (-len(g[1]), g[0]))[:12]
    rows = []
    for n, ((who, crate, kind), members) in enumerate(ranked, 1):
        files = collections.Counter(i["file"].split("/src/")[1] for i in members)
        rows.append([n, len(members), kind, crate, who, len(files), ", ".join(f"{f} ({c})" for f, c in sorted(files.items(), key=lambda x: (-x[1], x[0]))[:3])])
    out += table(["#", "blocks", "class", "crate", "lane", "files", "largest files"], rows)
    lanes = collections.Counter(lane(i["file"]) for i in inner)
    out += ["Internal blocks per lane:", ""] + table(["lane", "blocks"], [[k, v] for k, v in sorted(lanes.items(), key=lambda x: (-x[1], x[0]))])
    loose = collections.Counter(i["crate"] for i in inner if lane(i["file"]) == "none")
    out += ["Covered by no lane, by crate: " + ", ".join(f"{c} {n}" for c, n in sorted(loose.items(), key=lambda x: (-x[1], x[0]))) + ".", ""]

    callers, sole = collections.Counter(), collections.Counter()
    for i in blocks:
        callers.update(i["callees"])
        if i["primary"] == "internal_call" and len(i["callees"]) == 1:
            sole.update(i["callees"])
    out += ["## Internal `unsafe fn` with the most calling blocks", "",
            "`removes` counts the blocks that hold nothing else unsafe: they go when this one function becomes safe.", ""]
    out += table(["function", "calling blocks", "removes"], [[f"`{n}`", c, sole[n]] for n, c in sorted(callers.items(), key=lambda x: (-x[1], x[0]))[:40]])
    files = collections.defaultdict(collections.Counter)
    for i in blocks:
        files[i["file"]][i["primary"]] += 1
    out += ["## Files with the most blocks", ""]
    out += table(["file", "blocks", "boundary", "lane", "main classes"],
                 [[f, sum(c.values()), sum(c[k] for k in BOUNDARY), lane(f), ", ".join(f"{k} {n}" for k, n in sorted(c.items(), key=lambda x: (-x[1], x[0]))[:3])]
                  for f, c in sorted(files.items(), key=lambda x: (-sum(x[1].values()), x[0]))[:40]])
    return "\n".join(out)


def totals(text: str) -> dict[str, int]:
    """Blocks per class in a report: the last column of its first table that starts with `class`."""
    rows = re.findall(r"^\| (\w+) \|.* (\d+) \|$", text.partition("## Blocks by primary class")[2].partition("\n## ")[0], re.M)
    return {name: int(n) for name, n in rows}


def summary(old: dict[str, int], new: dict[str, int], items: list[dict]) -> str:
    """At most ten lines: totals, boundary against internal, and each class with its change since the previous report."""
    def show(name: str, value: int, before: int | None) -> str:
        return f"{name} {value}" + (f" ({value - before:+d})" if before is not None and value != before else "")

    def edge(of: dict[str, int]) -> int | None:
        return sum(of.get(k, 0) for k in BOUNDARY) if of else None
    was, now = edge(old), edge(new)
    fns = sum(i["kind"] == "unsafe_fn" for i in items)
    cells = [show(k, new[k], old.get(k)) for k in CLASSES]
    return "\n".join([show("unsafe blocks", new["total"], old.get("total")) + f"; unsafe fn {fns}",
                      show("boundary", now, was) + "; " + show("internal", new["total"] - now, old["total"] - was if old else None),
                      *("  " + ", ".join(cells[i:i + 2]) for i in range(0, len(cells), 2))])


def generated(text: str) -> str:
    return text[text.index(BEGIN) + len(BEGIN):text.index(END)].strip("\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--report", action="store_true")
    parser.add_argument("--sample", type=int)
    parser.add_argument("--seed", type=int, default=71)
    args = parser.parse_args()
    items = scan(args.root.resolve())
    # Rust that build scripts write is its own line and never part of the counts of the crates.
    sys.path.insert(0, str(ROOT / "tests"))
    from unsafe_ratchet_guard import generated_line, scan_generated
    print(generated_line(*scan_generated(args.root.resolve())), file=sys.stderr)
    if args.sample:
        blocks = [i for i in items if i["kind"] == "block"]
        items = random.Random(args.seed).sample(blocks, args.sample)
    if args.report:
        check_totals(args.root.resolve(), items)
        text, new = DOC.read_text(), report(args.root.resolve(), items).strip("\n")
        old = generated(text)
        print(summary(totals(old), totals(new), items))
        DOC.write_text(text.replace(old, new) if old else text.replace(BEGIN, f"{BEGIN}\n{new}"))
        return 0
    for item in items:
        print(json.dumps(item, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
