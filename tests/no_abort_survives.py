"""What a user, a plugin, a remote client or a tool outside can do never ends the editor.

An editor that ends takes the text of its user with it. Each case runs in an editor of its own that
holds a changed buffer, over the RPC of `--embed`: the editor has to answer afterwards, still with
that text, and where the case returns something it has to be what is written here. In most of the
cases nvim 0.12.6 aborts or crashes itself, so it is no reference; `--nvim` runs them there for a
look.

Usage: no_abort_survives.py [rvi-binary] [--nvim] [case...]
"""

from __future__ import annotations

import os
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from _editor_env import editor_env
from _nvim_oracle import pinned_nvim

TEXT = ["text that is not saved", "한글 second line"]
MEMORY_LIMIT = 1 << 20  # KiB


class Ended(Exception):
    """The editor is gone."""


class Raw(bytes):
    """Bytes that are MessagePack already."""


def pack(value: Any) -> bytes:
    match value:
        case Raw():
            return bytes(value)
        case None:
            return b"\xc0"
        case bool():
            return b"\xc3" if value else b"\xc2"
        case int():
            return b"\xd3" + struct.pack(">q", value)
        case str():
            data = value.encode()
            return b"\xdb" + struct.pack(">I", len(data)) + data
        case list():
            return b"\xdd" + struct.pack(">I", len(value)) + b"".join(map(pack, value))
        case dict():
            items = b"".join(pack(key) + pack(item) for key, item in value.items())
            return b"\xdf" + struct.pack(">I", len(value)) + items
    raise TypeError(value)


def unpack(data: bytes, at: int = 0) -> tuple[Any, int]:
    """The value at `at` and where it ends; IndexError when it is not complete."""

    def take(count: int) -> bytes:
        nonlocal at
        if at + count > len(data):
            raise IndexError
        at += count
        return data[at - count : at]

    def number(form: str) -> Any:
        return struct.unpack(">" + form, take(struct.calcsize(form)))[0]

    def items(count: int) -> list[Any]:
        nonlocal at
        found = []
        for _ in range(count):
            item, at = unpack(data, at)
            found.append(item)
        return found

    def table(count: int) -> dict[Any, Any]:
        flat = items(2 * count)
        return dict(zip(flat[::2], flat[1::2], strict=True))

    def text(count: int) -> str:
        return take(count).decode(errors="surrogateescape")

    head = take(1)[0]
    if head < 0x80:
        value: Any = head
    elif head < 0x90:
        value = table(head & 15)
    elif head < 0xA0:
        value = items(head & 15)
    elif head < 0xC0:
        value = text(head & 31)
    elif head >= 0xE0:
        value = head - 256
    elif head in (0xC0, 0xC2, 0xC3):
        value = {0xC0: None, 0xC2: False, 0xC3: True}[head]
    elif head in (0xC7, 0xC8, 0xC9):
        count = number("BHI"[head - 0xC7])
        value = ("ext", number("b"), take(count))
    elif 0xD4 <= head <= 0xD8:
        value = ("ext", number("b"), take(1 << (head - 0xD4)))
    elif head in (0xDE, 0xDF):
        value = table(number("H" if head == 0xDE else "I"))
    elif head in (0xDC, 0xDD):
        value = items(number("H" if head == 0xDC else "I"))
    elif head in (0xC4, 0xC5, 0xC6):
        value = text(number("BHI"[head - 0xC4]))
    elif head in (0xD9, 0xDA, 0xDB):
        value = text(number("BHI"[head - 0xD9]))
    else:
        value = number({0xCA: "f", 0xCB: "d", 0xCC: "B", 0xCD: "H", 0xCE: "I", 0xCF: "Q",
                        0xD0: "b", 0xD1: "h", 0xD2: "i", 0xD3: "q"}[head])
    return value, at


class Client:
    """One RPC connection to an editor. Requests are answered in turn; notifications are dropped."""

    def __init__(self, editor: "Editor", read: int, write: int) -> None:
        self.editor, self.read, self.write = editor, read, write
        self.data, self.count = b"", 0

    def send(self, message: list[Any]) -> None:
        try:
            os.write(self.write, pack(message))
        except OSError as error:
            raise Ended(self.editor.status()) from error

    def request(self, method: str, *args: Any) -> Any:
        """The result, or `("error", text)`."""
        self.count += 1
        self.send([0, self.count, method, list(args)])
        end = time.monotonic() + self.editor.limit
        while True:
            try:
                message, used = unpack(self.data)
            except IndexError:
                self._more(end, method)
                continue
            self.data = self.data[used:]
            if message[0] == 1 and message[1] == self.count:
                return ("error", message[2][1]) if message[2] else message[3]

    def _more(self, end: float, method: str) -> None:
        while not select.select([self.read], [], [], 0.2)[0]:
            self.editor.watch()
            if time.monotonic() > end:
                raise Ended(f"no answer to {method}")
        got = os.read(self.read, 1 << 16)
        if not got:
            raise Ended(self.editor.status())
        self.data += got


class Editor:
    limit = 40.0

    def __init__(self, binary: Path, home: Path, **env: str) -> None:
        self.binary, self.home = binary, home
        self.process = subprocess.Popen(
            [str(binary), "--clean", "--embed", "--headless", "-i", "NONE", "-n"],
            env=editor_env(binary, home, **env), cwd=home,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        )
        self.client = Client(self, self.process.stdout.fileno(), self.process.stdin.fileno())
        self.sockets: list[socket.socket] = []

    def watch(self) -> None:
        shown = subprocess.run(["/bin/ps", "-o", "rss=", "-p", str(self.process.pid)],
                               capture_output=True, text=True, check=False).stdout.strip()
        if shown and int(shown) > MEMORY_LIMIT:
            self.process.kill()
            raise Ended("more than 1 GiB of memory")

    def status(self) -> str:
        try:
            return f"exit status {self.process.wait(5)}"
        except subprocess.TimeoutExpired:
            return "the connection is closed"

    def lua(self, code: str, *args: Any) -> Any:
        return self.client.request("nvim_exec_lua", code, list(args))

    def start_another(self, stdin: int, *args: str) -> list[Any]:
        """Runs a second editor to its end: its exit status and the lines it wrote to the file `said`."""
        done = subprocess.run(
            [str(self.binary), "--clean", "-i", "NONE", "-n", *args], env=editor_env(self.binary, self.home),
            cwd=self.home, stdin=stdin, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=self.limit,
            check=False,
        )
        said = self.home / "said"
        return [done.returncode, said.read_text().splitlines() if said.exists() else []]

    def connect(self) -> Client:
        """Another client, on a socket."""
        address = self.lua("_G.server = _G.server or vim.fn.serverstart(...) return _G.server", str(self.home / "s"))
        link = socket.socket(socket.AF_UNIX)
        link.connect(address)
        self.sockets.append(link)
        return Client(self, link.fileno(), link.fileno())

    def close(self) -> None:
        for link in self.sockets:
            link.close()
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait()
        self.process.stdin.close()
        self.process.stdout.close()


CASES: dict[str, tuple[Callable[[Editor], Any], Any]] = {}
ANY = object()


def lua(name: str, code: str, want: Any = ANY) -> None:
    """A case that is a Lua chunk. `want` is what it returns."""
    CASES[name] = (lambda editor: editor.lua(code), want)


def case(name: str, want: Any = ANY) -> Callable[[Callable[[Editor], Any]], None]:
    def add(run: Callable[[Editor], Any]) -> None:
        CASES[name] = (run, want)

    return add


# A clipboard tool that fails now and then (#868). `answers` are what it gives one after the other,
# then nothing.
CLIPBOARD = r"""
local answers, asked = %s, 0
local function paste()
  asked = asked + 1
  local answer = answers[asked]
  return answer == nil and 0 or answer
end
vim.g.clipboard = {
  name = 'fails', cache_enabled = 0,
  copy = { ['+'] = function() return 0 end, ['*'] = function() return 0 end },
  paste = { ['+'] = paste, ['*'] = paste },
}
vim.cmd('enew')
local function keys(text) vim.api.nvim_feedkeys(vim.keycode(text), 'tx', false) end
local function lines() return vim.api.nvim_buf_get_lines(0, 0, -1, false) end
"""


# What `""` reads takes the place of a clipboard without an answer.
BEFORE = "vim.fn.setreg('z', 'before', 'cu') "


def clipboard(name: str, answers: str, code: str, want: Any = ANY) -> None:
    lua("clipboard: " + name, CLIPBOARD % answers + code, want)


ONE, TWO = "{{'hello'}, 'v'}", "{{'one', 'two', ''}, 'V'}"
clipboard("getreginfo() asks once", f"{{ {ONE} }}", "return vim.fn.getreginfo('+')",
          {"regcontents": ["hello"], "regtype": "v", "isunnamed": False})
clipboard("getreginfo() of two answers", f"{{ {ONE}, {TWO} }}", "return vim.fn.getreginfo('*')",
          {"regcontents": ["hello"], "regtype": "v", "isunnamed": False})
clipboard("getreginfo() of a block", "{ {{'ab', 'c'}, 'b'} }", "return vim.fn.getreginfo('+')",
          {"regcontents": ["ab", "c"], "regtype": "\x162", "isunnamed": False})
clipboard("getreginfo() without an answer", "{}", "return vim.tbl_count(vim.fn.getreginfo('+'))", 0)
clipboard("getreginfo() of an answer that is not valid", "{ {{1, 2}, 'V'} }",
          "return vim.tbl_count(vim.fn.getreginfo('+'))", ANY)
clipboard("the text and then the type", f"{{ {TWO} }}", BEFORE + "return { vim.fn.getreg('+'), vim.fn.getregtype('+') }",
          ["one\ntwo\n", "v"])
clipboard("the type and then the text", f"{{ {TWO} }}", "return { vim.fn.getregtype('+'), vim.fn.getreg('+') }",
          ["V", ""])
clipboard("CTRL-R in Insert mode asks once", f"{{ {TWO} }}", "keys('i<C-r>+<Esc>') return lines()",
          ["one", "two", ""])
clipboard("CTRL-R CTRL-O asks once", f"{{ {TWO} }}", "keys('i<C-r><C-o>+<Esc>') return lines()",
          ["one", "two", ""])
clipboard("CTRL-R of one line asks once", f"{{ {ONE} }}", "keys('i<C-r>+<Esc>') return lines()", ["hello"])
clipboard("CTRL-R without an answer", "{}", BEFORE + "keys('i<C-r>+<Esc>') return lines()", ["before"])
clipboard("CTRL-R on the command line", f"{{ {ONE} }}", "keys(':let g:got = \"<C-r>+\"<CR>') return vim.g.got", "hello")
clipboard(":registers with a text at the second look", f"{{ 0, {TWO} }}",
          "return vim.fn.execute('registers +')", "\nType Name Content\n  l  \"+   one^Jtwo^J")
clipboard(":registers with a text at the first look only", f"{{ {TWO} }}",
          "return vim.fn.execute('registers +')", "\nType Name Content")
for keys in ('"+p', '"+P', '"+gp', '"+]p', 'V"+p', 'viw"+p', "@+", ":put +<CR>", ":@+<CR>", ":let @+ .= 'x'<CR>"):
    for number in range(3):
        clipboard(f"{keys} after {number} answers", "{" + ", ".join([TWO] * number) + "}",
                  f"vim.api.nvim_buf_set_lines(0, 0, -1, false, {{'some words'}}) pcall(keys, [[{keys}]])")
for option in ("unnamed", "unnamedplus", "unnamed,unnamedplus"):
    for keys in ("yy", "p", "yyp", "ddp", "xp", "viwp", "<C-v>jd", "<C-v>jp", "yyVp", ":g/./normal yyp<CR>"):
        for answers in ("{}", f"{{ {TWO} }}", "{ {{1}, 'V'} }"):
            clipboard(f"{keys} with clipboard={option}, {answers}", answers,
                      f"vim.o.clipboard = '{option}' vim.api.nvim_buf_set_lines(0, 0, -1, false, {{'some words', 'more'}}) "
                      f"pcall(keys, [[{keys}]])")
# The write that waits for the end of a batch finds the register emptied by an answer that is not valid.
clipboard("a write that waits, and a bad answer", "{ {1, 2}, {1, 2}, {1, 2}, {1, 2} }",
          "vim.o.clipboard = 'unnamedplus' vim.api.nvim_buf_set_lines(0, 0, -1, false, {'one', 'two'}) "
          "pcall(vim.cmd, [[g/./execute 'normal! yy\"*yy' | silent! call getreg('*')]])")

# A build tree has no parsers of its own.
PARSER = f"vim.treesitter.language.add('lua', {{ path = '{pinned_nvim().parents[1]}/lib/nvim/parser/lua.so' }})\n"

# The logger of a parser outlives the coroutine that set it (#1100).
LOGGER = PARSER + r"""
vim.g.__ts_debug = %d
local parsers = {}
for k = 1, 8 do
  local b = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_lines(b, 0, -1, false, { 'local function f(a, b)', '  return a + b', 'end' })
  local co = coroutine.create(function() parsers[k] = vim.treesitter.get_parser(b, 'lua') end)
  assert(coroutine.resume(co))
end
for i = 1, 15 do
  collectgarbage()
  local junk = {}
  for j = 1, 800 do junk[j] = ('X'):rep(96) .. j end
end
local trees = 0
for k = 1, 8 do %s end
return trees
"""
for level in (1, 2):
    lua(f"tree-sitter log {level} after its coroutine", LOGGER % (level, "trees = trees + #parsers[k]:parse(true)"), 8)
    lua(f"tree-sitter log {level} in another coroutine",
        LOGGER % (level, "coroutine.wrap(function() trees = trees + #parsers[k]:parse(true) collectgarbage() end)()"), 8)
lua("tree-sitter logger that fails", PARSER + r"""
local parser = vim._create_ts_parser('lua')
coroutine.wrap(function() parser:_set_logger(true, true, function() error('no log') end) end)()
collectgarbage() collectgarbage()
local results = { pcall(parser.parse, parser, nil, 'local a = 1', true) }
local ok, message = coroutine.wrap(function() return pcall(parser.parse, parser, nil, 'local a = 1', true) end)()
return { results[1], ok, tostring(message):find('logger callback failed') ~= nil }
""", [False, False, True])
# TSNode:tree() read its first argument in place of the table that holds the tree (#1101).
for argument in ("", "1", "nil", "{'x'}", "{}", "'text'", "root, root", "function() end"):
    lua(f"node:tree({argument})", PARSER + f"""
local tree = vim.treesitter.get_string_parser('local x = 1', 'lua'):parse()[1]
local root = tree:root()
local got = root:named_child(0):tree({argument})
return {{ rawequal(got, tree), select('#', root:tree({argument})) }}
""", [True, 1])


def directory_as_stdin(name: str, want: list[Any], *args: str) -> None:
    def act(editor: Editor) -> Any:
        stdin = os.open(editor.home, os.O_RDONLY)
        try:
            return editor.start_another(stdin, *args)
        finally:
            os.close(stdin)

    CASES[f"a directory as standard input: {name}"] = (act, want)


# nvim reads it like a pipe: the first read fails, and that is the end of the stream (#1062). Not on Linux:
# epoll does not take a directory, libuv ends the program for it, and nvim ends there as rvim does.
SAY = "call writefile([string(d)], 'said', 'a')"
WAIT = ("-c", "sleep 100m", "-c", "call writefile(['alive'], 'said', 'a')", "-c", "qa!")
if sys.platform != "linux":
    directory_as_stdin("stdioopen()", [0, ["['']", "alive"]], "--headless",
                       "-c", f"call stdioopen({{'on_stdin': {{j, d, e -> execute(\"{SAY}\")}}}})", *WAIT)
    directory_as_stdin("stdioopen() for RPC", [1, []], "--headless", "-c", "call stdioopen({'rpc': v:true})", *WAIT)
    directory_as_stdin("--embed", [1, []], "--embed", *WAIT)
directory_as_stdin("a text to edit", ANY, "--headless", "-", *WAIT)


def run(binary: Path, name: str) -> str | None:
    """Why the case fails, or None."""
    act, want = CASES[name]
    with tempfile.TemporaryDirectory(prefix="no-abort-") as directory:
        editor = Editor(binary, Path(directory).resolve())
        try:
            editor.lua("vim.api.nvim_buf_set_lines(0, 0, -1, false, ...) _G.kept = vim.api.nvim_get_current_buf() "
                       "vim.o.hidden = true", TEXT)
            got = act(editor)
            editor.lua("vim.cmd('redraw!') vim.wait(20)")
            kept = editor.lua("return vim.api.nvim_buf_get_lines(_G.kept, 0, -1, false)")
            if kept != TEXT:
                return f"the text is {kept!r}"
            if want is not ANY and got != want:
                return f"got {got!r}, want {want!r}"
        except Ended as end:
            return f"the editor ended: {end}"
        finally:
            editor.close()
    return None


def main() -> int:
    options = [a for a in sys.argv[1:] if a == "--nvim"]
    args = [a for a in sys.argv[1:] if a not in options]
    binary = Path(args[0] if args else "target/release/rvi").resolve()
    names = [name for name in CASES if not args[1:] or any(part in name for part in args[1:])]
    failed = 0
    for name in names:
        why = run(pinned_nvim() if options else binary, name)
        if why:
            failed += 1
            print(f"FAIL {name}: {why}", file=sys.stderr, flush=True)
    print(f"no_abort_survives: {len(names) - failed}/{len(names)} cases")
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
