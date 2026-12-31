#!/usr/bin/env python3
# mode: no-binary (upcall declaration vs export signature guard)
"""Every `extern` upcall declaration must take the arguments its exported definition takes.

Lower crates declare upcalls by name and the linker only matches names. text declared
reovim_upcall_l4e_profile_setlimit(msec) while the export also takes a clock callback, so
spell suggestions called whatever the second argument register held (debug builds crashed
in spellsuggest()). Argument counts must match, and so must every primitive type, also when a side
spells it with a `type` alias of its file or a parent module. A pointer, a slice and a reference to
a `LiveBufferMut` (a pointer to a pointer) are three different things. A `safe fn` declaration needs an
export that is a safe `fn`: nothing else would tell its callers about a contract.

Most exports are written by `macro_rules!` macros, so those are expanded here. A `reovim_*`
declaration without a visible export fails the check: it would go unchecked otherwise.
"""
import re
import sys
from functools import cache
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / 'crates'
PLAIN = {'P', 'pointer to a handle', 'slice', '()', 'bool', 'usize', 'isize', 'f64'} | {f'{s}{n}' for s in 'iu' for n in (8, 16, 32, 64)}
TOKEN = re.compile(r'''
    (?P<skip>\s+|//[^\n]*|/\*.*?\*/)
  | (?P<str>[bc]?r(?P<h>\#*)".*?"(?P=h)|[bc]?"(?:[^"\\]|\\.)*"|b?'(?:[^'\\]|\\(?:x..|u\{[^}]*\}|.))')
  | (?P<tok>'\w+|r\#\w+|\d[\w.]*(?<!\.)|\w+|::|->|=>|\.\.=?|&&|\|\||.)
''', re.X | re.S)
CLOSE = {'(': ')', '[': ']', '{': '}'}


class Group(list):
    """A delimited token tree; plain tokens are strings."""

    def __init__(self, delim, items=()):
        super().__init__(items)
        self.delim = delim


class NoMatch(Exception):
    pass


@cache
def tokenize(text):
    stack = [Group('')]
    for m in TOKEN.finditer(text):
        if m.lastgroup == 'skip' or m['skip']:
            continue
        tok = m[0]
        if m['str'] is None and tok in CLOSE:
            stack.append(Group(tok))
        elif m['str'] is None and tok in CLOSE.values():
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(tok)
    if len(stack) != 1:
        raise ValueError('unbalanced delimiters')
    return stack[0]


def is_ident(tok):
    return isinstance(tok, str) and re.match(r'[A-Za-z_]', tok) and not tok.endswith(('"', "'"))


def is_group(tok, delim):
    return isinstance(tok, Group) and tok.delim == delim


def type_end(toks, i):
    """Index after the type or path that starts at `i`."""
    depth = 0
    while i < len(toks):
        tok = toks[i]
        if tok == '<':
            depth += 1
        elif tok == '>':
            if depth == 0:
                break
            depth -= 1
        elif depth == 0 and (tok in (',', ';', '=', '=>', '|', ':', 'where') or is_group(tok, '{')):
            break
        i += 1
    return i


def expr_end(toks, i):
    depth = 0
    while i < len(toks):
        if toks[i] == '<' and toks[i - 1] == '::' or depth and toks[i] == '<':
            depth += 1
        elif depth and toks[i] == '>':
            depth -= 1
        elif depth == 0 and toks[i] in (',', ';', '=>'):
            break
        i += 1
    return i


def fragment_end(kind, toks, i):
    if kind == 'vis':
        if i < len(toks) and toks[i] == 'pub':
            i += 1
            if i < len(toks) and is_group(toks[i], '('):
                i += 1
        return i
    if i >= len(toks):
        raise NoMatch
    if kind == 'tt':
        return i + 1
    if kind == 'ident':
        end = i + 1 if is_ident(toks[i]) else i
    elif kind == 'literal':
        j = i + (toks[i] == '-')
        ok = j < len(toks) and isinstance(toks[j], str) and re.match(r'''\d|[bc]?r?\#*["']|true$|false$''', toks[j])
        end = j + 1 if ok else i
    elif kind == 'block':
        end = i + 1 if is_group(toks[i], '{') else i
    elif kind == 'lifetime':
        end = i + 1 if isinstance(toks[i], str) and toks[i].startswith("'") else i
    elif kind == 'meta':
        end = len(toks)
    elif kind in ('ty', 'path'):
        end = type_end(toks, i)
    elif kind in ('expr', 'pat', 'pat_param', 'stmt'):
        end = expr_end(toks, i)
    else:
        raise ValueError(f'unsupported macro fragment {kind}')
    if end == i:
        raise NoMatch
    return end


def repetition(pat, i):
    """Separator, operator and next index of the `$( ... ) sep op` whose group is at `i`."""
    sep = None
    i += 1
    if pat[i] not in ('*', '+', '?'):
        sep = pat[i]
        i += 1
    return sep, pat[i], i + 1


def match(pat, toks, i, binds):
    """Match a macro pattern from `toks[i]`; return the next index."""
    p = 0
    while p < len(pat):
        if pat[p] == '$' and is_group(pat[p + 1], '('):
            inner = pat[p + 1]
            sep, op, p = repetition(pat, p + 1)
            rounds = []
            while i < len(toks) or not rounds:
                one = {}
                try:
                    j = i
                    if rounds and sep:
                        if toks[j] != sep:
                            break
                        j += 1
                    j = match(inner, toks, j, one)
                except (NoMatch, IndexError):
                    break
                if j == i:
                    break
                rounds.append(one)
                i = j
                if op == '?':
                    break
            if op == '+' and not rounds:
                raise NoMatch
            for name in names_in(inner):
                binds[name] = [r[name] for r in rounds]
        elif pat[p] == '$' and p + 2 < len(pat) and pat[p + 2] == ':':
            end = fragment_end(pat[p + 3], toks, i)
            binds[pat[p + 1]] = tuple(toks[i:end])
            i, p = end, p + 4
        elif i >= len(toks):
            raise NoMatch
        elif isinstance(pat[p], Group):
            if not is_group(toks[i], pat[p].delim) or match(pat[p], toks[i], 0, binds) != len(toks[i]):
                raise NoMatch
            i, p = i + 1, p + 1
        else:
            if toks[i] != pat[p]:
                raise NoMatch
            i, p = i + 1, p + 1
    return i


def names_in(toks):
    out = []
    for i, tok in enumerate(toks):
        if isinstance(tok, Group):
            out += names_in(tok)
        elif tok == '$' and i + 1 < len(toks) and is_ident(toks[i + 1]):
            out.append(toks[i + 1])
    return out


def transcribe(body, binds):
    out, i = [], 0
    while i < len(body):
        tok = body[i]
        if tok == '$' and i + 1 < len(body) and is_group(body[i + 1], '('):
            inner = body[i + 1]
            sep, _, i = repetition(body, i + 1)
            lists = [n for n in names_in(inner) if isinstance(binds.get(n), list)]
            for k in range(max((len(binds[n]) for n in lists), default=0)):
                if k and sep:
                    out.append(sep)
                out += transcribe(inner, {**binds, **{n: binds[n][k] for n in lists}})
        elif tok == '$' and i + 1 < len(body) and body[i + 1] in binds:
            out += binds[body[i + 1]]
            i += 2
        elif isinstance(tok, Group):
            out.append(Group(tok.delim, transcribe(tok, binds)))
            i += 1
        else:
            out.append(tok)
            i += 1
    return out


def macro_rules(group):
    """(pattern, body) pairs of a `macro_rules!` group."""
    return [(group[i], group[i + 2]) for i in range(len(group) - 2)
            if group[i + 1] == '=>' and isinstance(group[i], Group) and isinstance(group[i + 2], Group)]


def expand(rules, args):
    for pat, body in rules:
        binds = {}
        try:
            if match(pat, args, 0, binds) == len(args):
                return transcribe(body, binds)
        except (NoMatch, IndexError):
            pass
    return None


def text(toks):
    """Source text of a token list, without the spaces that do not matter."""
    out = ''
    for tok in toks:
        piece = tok.delim + text(tok) + CLOSE.get(tok.delim, '') if isinstance(tok, Group) else tok
        out += (' ' if re.search(r'\w$', out) and re.match(r'\w', piece) else '') + piece
    return out


def norm(ty, alias):
    if len(ty) == 1 and alias(ty[0]):
        return norm(alias(ty[0]), alias)
    ty = re.sub(r'(\w+::)+', '', re.sub(r'\s+', '', text(ty)))
    # A live buffer or window is itself a pointer: a reference to one is not a pointer to the editor's
    # object. undo in storage passed the buffer where the export had begun to take `&mut LiveBufferMut`.
    ty = re.sub(r"'\w+", '', ty)
    inner = ty[len('Option<'):-1] if ty.startswith('Option<') else ty
    if re.match(r'[&*](mut|const)?(Option<)?Live(Buffer|Window)(Mut)?\b', inner):
        return 'pointer to a handle'
    if re.match(r'&(mut)?(\[[^;]*\]$|C?[sS]tr$)', inner):
        return 'slice'
    if re.match(r'Live(Buffer|Window)(Mut)?\b', inner):
        return 'P'
    if ty.startswith(('*', '&', 'Option<', 'unsafe', 'extern', 'fn')):
        return 'P'
    return {'c_int': 'i32', 'c_uint': 'u32', 'size_t': 'usize', 'c_long': 'i64', 'c_char': 'i8'}.get(ty, ty)


def signature(toks, i, alias):
    """Normalized argument and return types of the `fn` whose parameter group is `toks[i]`."""
    args, params = [], list(toks[i])
    p = 0
    while p < len(params):
        while params[p] == '#':
            p += 2
        if params[p] == '..':
            args.append('...')
            break
        colon = params.index(':', p)
        end = type_end(params, colon + 1)
        args.append(norm(params[colon + 1:end], alias))
        p = end + 1
    ret = '()'
    if i + 1 < len(toks) and toks[i + 1] == '->':
        ret = norm(toks[i + 2:type_end(toks, i + 2)], alias)
    return args, ret


def qualified(toks, i, word):
    """Whether `word` is among the qualifiers (`pub unsafe extern "C"`) of the `fn` at `toks[i]`."""
    for tok in reversed(toks[:i]):
        if tok == word:
            return True
        if not isinstance(tok, str) or not (tok in ('extern', 'const', 'pub') or tok.startswith('"')):
            return False
    return False


def literal(toks):
    """String that a literal, `concat!` or `stringify!` expression spells."""
    return ''.join(literal(tok) if isinstance(tok, Group) else tok.strip('"') for tok in toks
                   if tok not in (',', '!', 'concat', 'stringify'))


def symbol(attr, name):
    """Linker name that attribute `attr` gives the function `name`, or `None`."""
    inner = attr[1] if len(attr) == 2 and attr[0] == 'unsafe' and isinstance(attr[1], Group) else attr
    if list(inner) == ['no_mangle']:
        return name
    if inner[:2] in (['export_name', '='], ['link_name', '=']):
        return literal(inner[2:])
    return None


class Scan:
    def __init__(self):
        self.macros = {}
        self.aliases = {}
        self.uses = []
        self.defs = {}
        self.decls = []

    @staticmethod
    def nearest(found, path):
        """Entry of `found` (by file) seen from `path`: its own file, then the parent modules."""
        if path in found:
            return found[path]
        for parent in list(path.parents)[:len(path.relative_to(ROOT).parts) - 1]:
            for owner in (parent / 'mod.rs', parent / 'lib.rs', parent.with_suffix('.rs')):
                if owner in found:
                    return found[owner]
        return None

    def rules(self, name, path):
        found = self.macros.get(name, {})
        return self.nearest(found, path) or (next(iter(found.values())) if len(found) == 1 else None)

    def alias(self, path):
        return lambda name: self.nearest(self.aliases.get(name, {}), path) if isinstance(name, str) else None

    def collect(self, toks, path):
        for i, tok in enumerate(toks):
            if tok == 'macro_rules' and toks[i + 1] == '!':
                rules = macro_rules(toks[i + 3])
                self.macros.setdefault(toks[i + 2], {}).setdefault(path, []).extend(rules)
            elif tok == 'type' and toks[i + 2:i + 3] == ['=']:
                target = toks[i + 3:type_end(toks, i + 3)]
                known = self.aliases.setdefault(toks[i + 1], {}).setdefault(path, target)
                if known != target or target == [toks[i + 1]]:
                    self.aliases[toks[i + 1]][path] = None
            elif isinstance(tok, Group):
                self.collect(tok, path)

    def walk(self, toks, path):
        attrs, i = [], 0
        while i < len(toks):
            tok = toks[i]
            if tok == '#' and i + 1 < len(toks) and is_group(toks[i + 1], '['):
                attrs.append(toks[i + 1])
                i += 2
                continue
            if any(text(a) == 'cfg(test)' for a in attrs):
                while i < len(toks) and toks[i] != ';' and not is_group(toks[i], '{'):
                    i += 1
                attrs, i = [], i + 1
                continue
            if tok == 'macro_rules':
                attrs, i = [], i + 4
                continue
            if tok == 'extern' and i + 2 < len(toks) and is_group(toks[i + 2], '{'):
                self.declare(toks[i + 2], path)
                attrs, i = [], i + 3
                continue
            if tok == 'fn' and i + 2 < len(toks) and is_group(toks[i + 2], '('):
                names = [n for n in (symbol(a, toks[i + 1]) for a in attrs) if n]
                if names:
                    self.defs.setdefault(names[0], []).append(
                        (*signature(toks, i + 2, self.alias(path)), qualified(toks, i, 'unsafe'), path))
            if is_ident(tok) and i + 2 < len(toks) and toks[i + 1] == '!' and isinstance(toks[i + 2], Group):
                rules = self.rules(tok, path) if tok in self.exporting else None
                body = expand(rules, toks[i + 2]) if rules else None
                if body is not None:
                    self.walk(body, path)
                attrs, i = [], i + 3
                continue
            if isinstance(tok, Group):
                self.walk(tok, path)
            if tok == ';' or is_group(tok, '{'):
                attrs = []
            i += 1

    def declare(self, block, path):
        attrs = []
        for i, tok in enumerate(block):
            if tok == '#':
                attrs.append(block[i + 1])
            elif tok == 'fn' and is_group(block[i + 2], '('):
                name = next((n for n in (symbol(a, None) for a in attrs) if n), block[i + 1])
                self.decls.append((name, *signature(block, i + 2, self.alias(path)), qualified(block, i, 'safe'), path))
            elif tok == ';':
                attrs = []

    def find_exporting(self):
        """Names of the macros that write an export or a declaration, directly, through another, or
        through the macro that a caller names (`$then! { .. }`)."""
        bodies = {name: ' '.join(text(b) for rules in found.values() for _, b in rules)
                  for name, found in self.macros.items()}
        self.exporting = {n for n, b in bodies.items() if re.search(r'no_mangle|export_name|extern"|\$\w+!', b.replace(' ', ''))}
        while True:
            more = {n for n, b in bodies.items() if n not in self.exporting
                    and any(re.search(rf'\b{m}!', b) for m in self.exporting)}
            if not more:
                return
            self.exporting |= more


def main():
    scan = Scan()
    sources = [(path, path.read_text()) for path in sorted(ROOT.rglob('*.rs'))]
    for path, source in sources:
        if re.search(r'macro_rules!|\btype \w+ =', source):
            scan.collect(tokenize(source), path)
    scan.find_exporting()
    wanted = re.compile(r'no_mangle|export_name|extern "|\b(?:' + '|'.join(sorted(scan.exporting)) + r')!')
    for path, source in sources:
        if wanted.search(source):
            scan.walk(tokenize(source), path)

    checked, safe_checked, bad, unseen = 0, 0, [], set()
    for name, args, ret, safe, path in scan.decls:
        if name not in scan.defs:
            if name.startswith('reovim_'):
                unseen.add(f'{path.relative_to(ROOT)}: {name}')
            continue
        checked += 1
        x = [*args, ret]
        for def_args, def_ret, def_unsafe, def_path in scan.defs[name]:
            y = [*def_args, def_ret]
            safe_checked += safe
            if safe and def_unsafe:
                bad.append(f'{path.relative_to(ROOT)}: {name} is declared `safe fn`; '
                           f'{def_path.relative_to(ROOT)} exports an `unsafe fn`')
            if len(x) != len(y) or any(p != q and {p, q} <= PLAIN for p, q in zip(x, y)):
                bad.append(f"{path.relative_to(ROOT)}: {name}({', '.join(args)}) -> {ret}; "
                           f"{def_path.relative_to(ROOT)} exports ({', '.join(def_args)}) -> {def_ret}")
    if bad:
        sys.exit('upcall_decl_abi_verify: declarations disagree with their export:\n' + '\n'.join(bad))
    if unseen:
        sys.exit('upcall_decl_abi_verify: declarations whose export this check cannot see:\n' + '\n'.join(sorted(unseen)))
    if safe_checked < 40:
        sys.exit(f'upcall_decl_abi_verify: only {safe_checked} safe declarations seen; the parser is broken')
    # A floor for the parser, not a goal: declarations go away with the raw C signatures.
    if checked < 1300:
        sys.exit(f'upcall_decl_abi_verify: only {checked} declarations matched an export; the parser is broken')
    print(f'upcall_decl_abi_verify: ok ({checked} declarations, {safe_checked} of them safe)')


if __name__ == '__main__':
    main()
