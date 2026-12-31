# make-test: skip (library of tests/unsafe_ratchet_guard.py, which runs its self test)
"""Finds safe functions that dereference one of their own raw-pointer parameters.

`fn len(p: *const u8) -> usize { unsafe { *p } .. }` is unsound: safe code may pass any pointer. The
counter behind `raw_deref_safe_fn` in tests/unsafe_ratchet_guard.py. A function counts when it is not
`unsafe fn`, is not test code, has a parameter written `*const T` / `*mut T` (or a `type` of the same
file that is one), and in one of its unsafe blocks reads, writes, offsets, frees or borrows through
that parameter or through a local that is the parameter itself (`let q = p.cast();`).

Functions made by a `macro_rules!` macro are counted per expansion: `Macros` matches each invocation
against the macro's arms and writes the arm out. Not seen:
  - a pointer that is only handed on to another call (that call's own signature is what counts);
  - a pointer inside a struct, tuple, `Option` or `NonNull` parameter, or a type alias of another file;
  - a pointer that reaches the dereference through any longer chain of locals or a closure;
  - functions written by a build script, a proc macro, or a macro that builds another macro.
An invocation of a function-making macro that no arm matches is returned in `unexpanded`.
"""
from __future__ import annotations

import re
from pathlib import Path

RAW_RE = re.compile(r"\*\s*(?:mut|const)\b")
FN_RE = re.compile(r"\bfn\s+(?:r#)?([A-Za-z_]\w*)\s*(?:<[^({]*>)?\s*\(")
UNSAFE_PREFIX_RE = re.compile(r"\bunsafe\s+(?:extern\s*(?:\"[^\"]*\"\s*)?)?$")
TOKEN_RE = re.compile(r"[bc]?\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])'|'?\w+|=>|->|::|\.\.=|\.\.|&&|\|\||[=!<>+\-*/]=|\S", re.S)
MACRO_RE = re.compile(r"\bmacro_rules!\s*(\w+)\s*[{(]")
PAIRS = {"(": ")", "[": "]", "{": "}"}
# What may follow a `$x:ty` / `$x:expr` fragment, so where it ends.
FRAGMENT_END = {
    "ty": {",", ";", "=", "=>", "{", "[", ":", "|", "as", "where"},
    "expr": {",", ";", "=>"},
    "path": {",", ";", "=", "=>", "{", "[", ":", "|", "as", "where"},
    "pat": {",", "=", "=>", "if", "in"},
    "stmt": {",", ";", "=>"},
}


def close_of(tokens, start: int) -> int:
    """Index just past the bracket that closes the one at `start`."""
    depth = 0
    for i in range(start, len(tokens)):
        if tokens[i] in PAIRS:
            depth += 1
        elif tokens[i] in (")", "]", "}"):
            depth -= 1
            if depth == 0:
                return i + 1
    return len(tokens)


def join(tokens: list[str]) -> str:
    out: list[str] = []
    for tok in tokens:
        if out and re.match(r"['\w]", tok) and re.match(r"['\w]", out[-1]):
            out.append(" ")
        out.append(tok)
    return "".join(out)


class Rounds(list):
    """The values one variable took over the rounds of a repetition."""


def parse_pattern(tokens: list[str], matcher: bool) -> list[tuple]:
    """Matcher or transcriber as nodes: tok, var(name, kind), rep(nodes, separator, operator)."""
    nodes: list[tuple] = []
    i = 0
    while i < len(tokens):
        if tokens[i] == "$" and i + 1 < len(tokens) and tokens[i + 1] == "(":
            end = close_of(tokens, i + 1)
            inner = parse_pattern(tokens[i + 2 : end - 1], matcher)
            separator = None
            if tokens[end] not in ("*", "+", "?"):
                separator, end = tokens[end], end + 1
            nodes.append(("rep", inner, separator, tokens[end]))
            i = end + 1
        elif tokens[i] == "$" and i + 1 < len(tokens):
            if matcher and tokens[i + 2 : i + 3] == [":"]:
                nodes.append(("var", tokens[i + 1], tokens[i + 3]))
                i += 4
            else:
                nodes.append(("var", tokens[i + 1], ""))
                i += 2
        else:
            nodes.append(("tok", tokens[i]))
            i += 1
    return nodes


def fragment_end(tokens: list[str], i: int, kind: str) -> int | None:
    if kind == "vis":
        if i < len(tokens) and tokens[i] == "pub":
            return close_of(tokens, i + 1) if tokens[i + 1 : i + 2] == ["("] else i + 1
        return i
    if i >= len(tokens) or tokens[i] in (")", "]", "}"):
        return None
    if kind in ("ident", "lifetime", "literal"):
        if kind == "literal" and tokens[i] == "-":
            return i + 2
        ok = {"ident": r"[A-Za-z_]", "lifetime": r"'\w", "literal": r"[bc]?\"|'.|\d|true$|false$"}[kind]
        return i + 1 if re.match(ok, tokens[i]) else None
    if kind in ("tt", "block", "meta", "item"):
        if kind == "block" and tokens[i] != "{":
            return None
        if kind == "item":
            while i < len(tokens) and tokens[i] not in ("{", ";"):
                i = close_of(tokens, i) if tokens[i] in PAIRS else i + 1
        if kind == "meta":
            while i < len(tokens) and tokens[i] not in (",", ")", "]", "}"):
                i = close_of(tokens, i) if tokens[i] in PAIRS else i + 1
            return i
        return close_of(tokens, i) if tokens[i] in PAIRS else i + 1
    stops = FRAGMENT_END[kind]
    start, angle = i, 0
    while i < len(tokens) and tokens[i] not in (")", "]", "}"):
        # `&mut [u8; 4]`: a bracket after these belongs to the type
        slice_type = tokens[i] == "[" and i > start and tokens[i - 1] in ("&", "mut", "const")
        if angle == 0 and tokens[i] in stops and i > start and not slice_type:
            break
        if kind in ("ty", "path"):
            angle += (tokens[i] == "<") - (tokens[i] == ">")
            if angle < 0:
                break
        elif tokens[i] == "|" and (i == start or tokens[i - 1] in ("move", "=", "return")):
            i = tokens.index("|", i + 1)  # a closure's parameters may hold commas
        i = close_of(tokens, i) if tokens[i] in PAIRS else i + 1
    return i if i > start else None


def match_nodes(nodes: list[tuple], tokens: list[str], i: int, bound: dict) -> int | None:
    for node in nodes:
        if node[0] == "tok":
            if i >= len(tokens) or tokens[i] != node[1]:
                return None
            i += 1
        elif node[0] == "var":
            end = fragment_end(tokens, i, node[2])
            if end is None:
                return None
            bound[node[1]] = tokens[i:end]
            i = end
        else:
            rounds: list[dict] = []
            while node[3] != "?" or not rounds:
                at = i
                if rounds and node[2] is not None:
                    if at >= len(tokens) or tokens[at] != node[2]:
                        break
                    at += 1
                one: dict = {}
                end = match_nodes(node[1], tokens, at, one)
                if end is None or end == i:
                    break
                rounds.append(one)
                i = end
            if node[3] == "+" and not rounds:
                return None
            for name in names_in(node[1]):
                bound[name] = Rounds(r.get(name) for r in rounds)
    return i


def names_in(nodes: list[tuple]) -> set[str]:
    out: set[str] = set()
    for node in nodes:
        out |= {node[1]} if node[0] == "var" else names_in(node[1]) if node[0] == "rep" else set()
    return out


def transcribe(nodes: list[tuple], bound: dict) -> list[str]:
    out: list[str] = []
    for node in nodes:
        if node[0] == "tok":
            out.append(node[1])
        elif node[0] == "var":
            value = bound.get(node[1])
            if value is None:
                out += ["crate"] if node[1] == "crate" else ["$", node[1]]
            else:
                out += value
        else:
            repeated = [n for n in names_in(node[1]) if isinstance(bound.get(n), Rounds)]
            count = max((len(bound[n]) for n in repeated), default=0)
            for k in range(count):
                here = bound | {n: bound[n][k] for n in repeated if k < len(bound[n])}
                if k and node[2] is not None:
                    out.append(node[2])
                out += transcribe(node[1], here)
    return out


class Macros:
    """The function-making `macro_rules!` of a crate."""

    def __init__(self) -> None:
        self.found: dict[str, list[tuple[Path, list[tuple[list, list]]]]] = {}

    def add_file(self, path: Path, code: str) -> list[tuple[int, int]]:
        """Records the macros of a masked source file; returns the text spans of all its macros."""
        spans = []
        for m in MACRO_RE.finditer(code):
            tokens, end = tokens_to_close(code, m.end() - 1)
            spans.append((m.start(), end))
            if "fn" not in tokens:
                continue
            arms, i = [], 1
            while i < len(tokens) - 1:
                mid = close_of(tokens, i)
                end_arm = close_of(tokens, mid + 1)
                arms.append(
                    (parse_pattern(tokens[i + 1 : mid - 1], True), parse_pattern(tokens[mid + 2 : end_arm - 1], False))
                )
                i = end_arm + (tokens[end_arm : end_arm + 1] == [";"])
            self.found.setdefault(m.group(1), []).append((path, arms))
        return spans

    def arms(self, path: Path, name: str) -> list[tuple[list, list]] | None:
        """The macro `name` as `path` sees it: its own, else the one in the nearest directory."""
        known = self.found.get(name)
        if not known:
            return None

        def shared(other: Path) -> int:
            return sum(a == b for a, b in zip(path.with_suffix("").parts, other.with_suffix("").parts))

        return max(known, key=lambda entry: (entry[0] == path, shared(entry[0])))[1]

    def expand(self, path: Path, name: str, tokens: list[str], unexpanded: list[str], depth: int = 0) -> str:
        """Text of one invocation, with the function-making macros it invokes in turn written out too."""
        for matcher, body in self.arms(path, name) or ():
            bound: dict = {}
            if match_nodes(matcher, tokens, 0, bound) != len(tokens):
                continue
            out, i, text = transcribe(body, bound), 0, []
            while i < len(out):
                if out[i + 1 : i + 2] == ["!"] and out[i] in self.found and out[i + 2 : i + 3] and out[i + 2] in PAIRS:
                    end = close_of(out, i + 2)
                    if depth < 60:
                        text.append(self.expand(path, out[i], out[i + 3 : end - 1], unexpanded, depth + 1))
                    i = end
                else:
                    text.append(out[i])
                    i += 1
            return join(text)
        unexpanded.append(f"{path}: {name}!({join(tokens)[:60]}")
        return ""


def tokens_to_close(code: str, start: int) -> tuple[list[str], int]:
    """Tokens from the bracket at `start` to the one that closes it, and the offset past that."""
    tokens, depth = [], 0
    for m in TOKEN_RE.finditer(code, start):
        tok = m.group(0)
        tokens.append(tok)
        depth += (tok in PAIRS) - (tok in (")", "]", "}"))
        if depth == 0:
            return tokens, m.end()
    return tokens, len(code)


def raw_parameters(params: list[str], aliases: set[str]) -> list[str]:
    """Names of the raw-pointer parameters in the tokens between a function's parentheses."""
    out, i = [], 0
    while i < len(params):
        end, angle = i, 0
        while end < len(params) and (params[end] != "," or angle > 0):
            angle += (params[end] == "<") - (params[end] == ">")
            end = close_of(params, end) if params[end] in PAIRS else end + 1
        one = params[i:end]
        if one[:1] == ["mut"]:
            one = one[1:]
        if one[1:2] == [":"] and (one[2:4] in (["*", "const"], ["*", "mut"]) or len(one) == 3 and one[2] in aliases):
            out.append(one[0])
        i = end + 1
    return out


def dereferences(body: str, name: str) -> bool:
    same = {name}
    for m in re.finditer(r"\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]*)?=\s*(\w+)\s*(?:\.\s*cast(?:_mut|_const)?\s*(?:::\s*<[^;=]*>)?\(\s*\)\s*)*;", body):
        if m.group(2) in same:
            same.add(m.group(1))
    p = r"(?:" + "|".join(map(re.escape, sorted(same))) + r")\b"
    use = re.compile(
        r"\*\s*" + p + r"(?!\s*\()"
        r"|\b" + p + r"(?:\s*\.\s*cast(?:_mut|_const)?(?:\s*::\s*<[^>]*>)?\(\))*\s*\.\s*"
        r"(?:read|write|add|sub|offset|as_ref|as_mut|copy\w*|byte_\w+)\b"
        r"|\b(?:\w+_)?(?:from_raw_parts(?:_mut)?|from_ptr|from_raw_unchecked|from_raw|from_ref|copy_nonoverlapping|read|write|xfree|free)"
        r"\s*(?:::\s*<[^>]*>)?\(\s*" + p
    )
    for m in re.finditer(r"\bunsafe\s*\{", body):
        if use.search(body, m.end(), tokens_to_close(body, m.end() - 1)[1]):
            return True
    return False


def scan_text(code: str, skip: list[tuple[int, int]], aliases: set[str]) -> list[tuple[int, str]]:
    """(offset, name) of each such function in masked code, outside the `skip` spans."""
    found = []
    for m in FN_RE.finditer(code):
        if any(a <= m.start() < b for a, b in skip) or UNSAFE_PREFIX_RE.search(code, max(0, m.start() - 60), m.start()):
            continue
        params, end = tokens_to_close(code, m.end() - 1)
        names = raw_parameters(params[1:-1], aliases)
        if not names:
            continue
        brace = re.compile(r"[{;]").search(code, end)
        if not brace or brace.group(0) == ";":
            continue
        body = code[brace.start() : tokens_to_close(code, brace.start())[1]]
        if any(dereferences(body, name) for name in names):
            found.append((m.start(), m.group(1)))
    return found


def scan_crate(sources: dict[Path, tuple[str, list[tuple[int, int]]]]) -> tuple[list[tuple[Path, int, str]], list[str]]:
    """`sources` is path -> (masked code, test-only spans). Returns ((path, line, name) list, unexpanded list)."""
    macros, spans = Macros(), {}
    for path, (code, tests) in sources.items():
        spans[path] = macros.add_file(path, code) + tests
    invocation = re.compile(r"\b(" + "|".join(map(re.escape, macros.found)) + r")!\s*(?=[({\[])") if macros.found else None
    found, unexpanded = [], []
    for path, (code, _) in sources.items():
        aliases = {m.group(1) for m in re.finditer(r"\btype\s+(\w+)\s*=\s*\*", code)}
        for at, name in scan_text(code, spans[path], aliases):
            found.append((path, code.count("\n", 0, at) + 1, name))
        for m in invocation.finditer(code) if invocation else ():
            if any(a <= m.start() < b for a, b in spans[path]):
                continue
            tokens = tokens_to_close(code, m.end())[0]
            text = macros.expand(path, m.group(1), tokens[1:-1], unexpanded)
            line = code.count("\n", 0, m.start()) + 1
            found += [(path, line, name) for _, name in scan_text(text, [], aliases)]
    return found, unexpanded
