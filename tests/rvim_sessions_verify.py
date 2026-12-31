#!/usr/bin/env python3
"""`vim.rvim.sessions` sends what the user asks for to the right agent session, once, and only when it waits for input.

Every program is a fake one in a folder that is first in $PATH: `herdr` answers from a file and writes down how it was
called, `claude` reads its terminal and runs the hooks it was given, `codex` only writes down the call. No session, setting
or herdr server of the user is touched.

usage: rvim_sessions_verify.py <binary> [case]...
"""

import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from _editor_env import editor_env

BINARY = str(Path(sys.argv[1]).resolve())

# The answers have the form of herdr 0.9.5. `world` says what is there; `change` replaces values of the first agent after
# `change_after` lists.
HERDR = r"""
import json, os, sys, time
from pathlib import Path
here = Path(os.environ["FAKES"])
args = sys.argv[1:]
with (here / "calls").open("a") as file:
    file.write(json.dumps(["herdr", *args]) + "\n")
world = json.loads((here / "world").read_text())
lists = here / "lists"
def answer(result):
    print(json.dumps({"id": "x", "result": result}))
    sys.exit(0)
def fail(code):
    print(json.dumps({"id": "x", "error": {"code": code, "message": "fake " + code}}), file=sys.stderr)
    sys.exit(1)
def agents():
    keys = ("terminal_id", "agent", "agent_status", "pane_id", "cwd", "foreground_cwd", "state_change_seq", "agent_session")
    return [{k: a[k] for k in keys if k in a} for a in world["agents"]]
def change(n):
    if n > world.get("change_after", 1 << 30):
        world["agents"][0].update(world["change"])
if args == ["--version"]:
    print("herdr", world.get("version", "0.9.5"))
elif args == ["agent", "prompt", "--help"]:
    print(world.get("help", "Usage: herdr agent prompt <TARGET> <TEXT> [OPTIONS]"))
elif not world.get("server", True):
    fail("server_not_running")
elif args == ["agent", "list"]:
    time.sleep(world.get("slow", 0))
    n = int(lists.read_text() or 0) + 1 if lists.exists() else 1
    lists.write_text(str(n))
    change(n)
    print("nonsense") if world.get("nonsense") else answer({"type": "agent_list", "agents": agents()})
elif args[:3] == ["pane", "process-info", "--pane"]:
    change(int(lists.read_text() or 0) if lists.exists() else 0)
    [a] = [a for a in world["agents"] if a["pane_id"] == args[3]]
    processes = [{"pid": a["pid"], "name": "node", "argv": ["node", "/x/" + a["agent"] + ".js"]}] if "pid" in a else []
    answer({"type": "pane_process_info", "process_info": {"pane_id": args[3], "foreground_processes": processes}})
elif args[:2] == ["agent", "prompt"]:
    how = world.get("prompt", "ok")
    if how == "hang":
        time.sleep(20)
    elif how == "die":
        os.kill(os.getpid(), 9)
    elif how != "ok":
        fail(how)
    answer({"type": "agent_prompted", "agent": agents()[0]})
elif args[:2] == ["agent", "wait"]:
    until = [args[i + 1] for i, arg in enumerate(args) if arg == "--until"]
    end = time.monotonic() + 20
    while time.monotonic() < end and os.getppid() != 1:
        there = [a for a in json.loads((here / "world").read_text())["agents"] if a["pane_id"] == args[2]]
        if not there:
            fail("agent_not_running")
        if there[0]["agent_status"] in until:
            answer({"type": "agent_info"})
        time.sleep(0.02)
    fail("timeout")
elif args[:2] == ["pane", "split"]:
    answer({"type": "pane_info", "pane": {"pane_id": "w9:pN"}})
elif args[:2] == ["agent", "start"]:
    new = {"terminal_id": "t9", "pane_id": "w9:pN", "agent": args[4], "agent_status": "idle", "cwd": world["cwd"], "state_change_seq": 1, "pid": 99}
    world["agents"].append(new)
    (here / "world").write_text(json.dumps(world))
    fail("agent_not_ready") if world.get("not_ready") else answer({"type": "agent_started", "agent": agents()[-1], "argv": []})
else:
    sys.exit(2)
"""

# Reads its terminal as an agent does: a paste, then Enter. The words in `orders` are what it does next.
CLAUDE = r"""
import json, os, signal, subprocess, sys, time, tty
from pathlib import Path
here = Path(os.environ["FAKES"])
args = sys.argv[1:]
with (here / "calls").open("a") as file:
    file.write(json.dumps(["claude", *[a for a in args if not a.startswith("{")]]) + "\n")
hooks = json.loads(args[args.index("--settings") + 1])["hooks"] if "--settings" in args else {}
def fire(event, kind="", **said):
    for group in hooks.get(event, []):
        if not group.get("matcher") or kind in group["matcher"].split("|"):
            for hook in group["hooks"]:
                out = subprocess.run(["/bin/sh", "-c", hook["command"]], input=json.dumps(said), text=True, capture_output=True, check=True)
                assert out.stdout == "", out
tty.setraw(0)
fire("SessionStart", "startup", session_id=args[args.index("--session-id") + 1] if hooks else "", source="startup")
(here / "claude-ready").touch()
os.set_blocking(0, False)
# It says that it works when it has the paste, before the Enter.
is_early, is_told = (here / "early").exists(), False
got, done = b"", 0
end = time.monotonic() + 60
while time.monotonic() < end:
    try:
        got += os.read(0, 65536)
    except BlockingIOError:
        pass
    if is_early and not is_told and got.endswith(b"\x1b[201~"):
        fire("UserPromptSubmit")
        is_told = True
    if got.endswith(b"\r"):
        with (here / "calls").open("a") as file:
            file.write(json.dumps(["typed", got.decode()]) + "\n")
        if not is_told:
            fire("UserPromptSubmit")
        got, is_told = b"", False
    orders = (here / "orders").read_text().split() if (here / "orders").exists() else []
    for order in orders[done:]:
        done += 1
        if order == "approve":
            fire("PermissionRequest", "Bash")
        if order == "clear":
            fire("SessionStart", "clear", session_id="the next one", source="clear")
        if order == "stop":
            fire("Stop")
        if order == "suspend":
            os.kill(os.getpid(), signal.SIGTSTP)
        if order == "exit":
            sys.exit(0)
    time.sleep(0.01)
"""

CODEX = r"""
import json, os, sys
from pathlib import Path
with (Path(os.environ["FAKES"]) / "calls").open("a") as file:
    file.write(json.dumps(["codex", *sys.argv[1:]]) + "\n")
print("fake words", file=sys.stderr)
sys.exit(int(os.environ.get("CODEX_CODE", "0")))
"""

COMMON = """
local sessions = vim.rvim.sessions
local out = {}
local function show(...) for _, v in ipairs({ ... }) do out[#out + 1] = v end end
local function finish()
  local file = assert(io.open(vim.env.OUT .. '.new', 'wb'))
  file:write(vim.json.encode(out))
  file:close()
  vim.uv.fs_rename(vim.env.OUT .. '.new', vim.env.OUT)
  vim.cmd('qa!')
end
-- Calls a function of the module and waits for its callback, which has to come once.
local function get(name, ...)
  local args = vim.F.pack_len(...)
  local count, err, result = 0, nil, nil
  args[args.n + 1] = function(...) count = count + 1 err, result = ... end
  sessions[name](unpack(args, 1, args.n + 1))
  assert(count == 0, 'the callback came at once')
  assert(vim.wait(25000, function() return count > 0 end, 5), name .. ' has no end')
  assert(count == 1)
  if err then return 'error: ' .. err end
  return result
end
local function word(sent)
  if type(sent) ~= 'table' then return sent or 'nothing' end
  return sent.status .. (sent.reason and ' ' .. sent.reason or '')
end
local function send(n, text) return word(get('send', n, text or ('batch ' .. n), nil)) end
local function flush() return word(get('flush', nil)) end
local function queue()
  return vim.tbl_map(function(b) return b.batch .. ' ' .. b.state end, get('queue', nil))
end
-- Answers a question with the n-th of `answers`, and shows it.
local answers = {}
vim.ui.select = function(items, opts, callback)
  local answer = table.remove(answers, 1)
  show({ opts.prompt, items })
  callback(items[answer], answer)
end
"""


class World:
    def __init__(self, directory: Path, with_herdr: bool = True) -> None:
        directory.mkdir()
        self.dir = directory.resolve()
        self.root = self.dir / "it's a project"
        self.bin = self.dir / "bin"
        for folder in (self.root, self.bin, self.dir / "home"):
            folder.mkdir()
        for name, text in {"herdr": HERDR, "claude": CLAUDE, "codex": CODEX}.items():
            if name != "herdr" or with_herdr:
                (self.bin / name).write_text(f"#!{sys.executable} -I\n{text}")
                (self.bin / name).chmod(0o755)
        env = editor_env(BINARY, home=self.dir / "home")
        self.env = env | {"PATH": f"{self.bin}:{env['PATH']}", "FAKES": str(self.dir)}
        self.git("init", "-q", "-b", "main")
        (self.root / "a.txt").write_text("a\n")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")
        self.agent = {"terminal_id": "t1", "pane_id": "w1:p1", "agent": "claude", "agent_status": "idle", "cwd": "/",
                      "foreground_cwd": str(self.root), "state_change_seq": 5, "pid": 71}
        self.set()

    def git(self, *args: str) -> None:
        who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"]
        subprocess.run(["git", *who, *args], cwd=self.root, env=self.env, check=True, timeout=30)

    def set(self, agents: list[dict] | None = None, **more: object) -> None:
        """What the fake herdr sees. Each agent is `self.agent` with other values; None takes one away."""
        (self.dir / "lists").write_text("")
        all_ = [{k: v for k, v in (self.agent | a).items() if v is not None} for a in ([{}] if agents is None else agents)]
        new = self.dir / "world.new"
        new.write_text(json.dumps({"agents": all_, "cwd": str(self.root)} | more))
        new.rename(self.dir / "world")

    def start(self, script: str, number: int = 0, **extra: str) -> subprocess.Popen:
        file = self.dir / f"script{number}.lua"
        file.write_text(COMMON + script)
        env = self.env | {"OUT": str(self.dir / f"out{number}")} | extra
        command = [BINARY, "--headless", "-u", "NONE", "-i", "NONE", "-n", "-c", "silent edit a.txt", "-S", str(file)]
        return subprocess.Popen(command, cwd=self.root, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def result(self, editor: subprocess.Popen, number: int = 0) -> list:
        out = self.dir / f"out{number}"
        end = time.monotonic() + 60
        while editor.poll() is None and time.monotonic() < end:
            time.sleep(0.01)
        if not out.exists():
            # An error of the script leaves the editor open.
            editor.kill()
            said, _ = editor.communicate(timeout=30)
            raise AssertionError(said.decode(errors="replace"))
        editor.communicate(timeout=30)
        result = json.loads(out.read_bytes())
        out.rename(out.with_name("old"))
        return result

    def lua(self, script: str, **extra: str) -> list:
        # An error of the script is to end the editor at once.
        body = f"local ok, err = xpcall(function()\n{script}\nend, debug.traceback)\nif not ok then io.stderr:write(err) vim.cmd('cquit') end\nfinish()"
        return self.result(self.start(body, **extra))

    def calls(self, *start: str) -> list[list[str]]:
        file = self.dir / "calls"
        calls = [json.loads(line) for line in file.read_text().splitlines()] if file.exists() else []
        return [call[len(start):] for call in calls if call[: len(start)] == list(start)]

    def prompts(self) -> list[list[str]]:
        return [call for call in self.calls("herdr", "agent", "prompt") if call != ["--help"]]


def check(what: str, got: object, want: object) -> None:
    assert got == want, f"{what}:\n  got  {got}\n  want {want}"


def wait_for(what: str, is_true) -> None:
    end = time.monotonic() + 30
    while not is_true():
        assert time.monotonic() < end, f"no {what}"
        time.sleep(0.02)


ASK = ["claude (herdr w1:p1): its state is not known. Send now?", ["Send", "Keep in the queue"]]


def not_loaded(world: World) -> None:
    file = world.dir / "plain.lua"
    file.write_text("""
      vim.fn.writefile({ tostring(package.loaded['vim.rvim.sessions']), tostring(rawget(vim.rvim, 'sessions')) }, vim.env.OUT)
      vim.cmd('qa!')
    """)
    command = [BINARY, "--headless", "-u", "NONE", "-i", "NONE", "-S", str(file)]
    subprocess.run(command, cwd=world.root, env=world.env | {"OUT": str(world.dir / "plain")}, check=True, timeout=60)
    check("nothing is loaded at the start", (world.dir / "plain").read_text(), "nil\nnil\n")
    check("nothing runs at the start", world.calls(), [])


def states(world: World) -> None:
    cases = [("idle", "sent"), ("done", "sent"), ("working", "queued working"), ("blocked", "queued approval"),
             ("unknown", "queued unknown"), ("new word", "queued unknown")]
    for n, (status, want) in enumerate(cases, 1):
        world.set([{"agent_status": status}])
        before = len(world.prompts())
        got = world.lua(f"answers = {{ 2 }} show(send({n}))")
        check(status, got, [ASK, want] if "unknown" in want else [want])
        check(f"{status}: sent", world.prompts()[before:], [["w1:p1", f"batch {n}"]] if want == "sent" else [])
    # The session is ready again, but nothing goes without the user.
    world.set()
    check("the queue", world.lua("show(queue()) vim.wait(300) show(queue())"), [["3 queued", "4 queued", "5 queued", "6 queued"]] * 2)
    check("not by itself", len(world.prompts()), 2)
    check("all at once", world.lua("show(flush(), queue(), flush())"), ["sent", [], "nothing"])
    check("their text", world.prompts()[2:], [["w1:p1", "batch 3\n\nbatch 4\n\nbatch 5\n\nbatch 6"]])
    world.set([{"agent_status": "unknown"}])
    check("the user says so", world.lua("answers = { 1 } show(send(7))"), [ASK, "sent"])
    # The state that herdr knows is older than what was just sent.
    world.set()
    check("two in a row", world.lua("show(send(8), send(9))"), ["sent", "queued working"])


def refusal(world: World) -> None:
    got = []
    for n, code, want in [(1, "agent_blocked", "queued refused"), (1, "agent_not_found", "queued refused"), (2, "agent_prompt_failed", "unsure")]:
        world.set(prompt=code)
        got = world.lua(f"local s = get('send', {n}, 'text', nil) show(word(s), s.message, queue())")
        check(code, got[:2], [want, f"fake {code}"])
    check("the queue", got[2], ["1 queued", "2 unsure"])
    world.set()
    before = len(world.prompts())
    check("later", world.lua("show(flush(), queue())"), ["sent", ["2 unsure"]])
    check("only the refused one", world.prompts()[before:], [["w1:p1", "text"]])


MAYBE = ["Send it again", "It arrived", "Decide later"]


def end_while_sending(world: World) -> None:
    world.set(prompt="die")
    check("herdr is killed", world.lua("show(send(5))"), ["unsure"])
    # The editor is killed while herdr sends.
    world.set(prompt="hang")
    editor = world.start("show(send(1))")
    wait_for("prompt", lambda: ["w1:p1", "batch 1"] in world.prompts())
    check("another editor meanwhile", world.result(world.start("show(send(1)) finish()", 1), 1), ["queued busy"])
    editor.kill()
    editor.wait(timeout=60)
    world.set()
    before = len(world.prompts())
    maybe = ["Batch 1 may have arrived already", MAYBE]
    check("not again", world.lua("answers = { 3 } show(queue(), flush(), send(1))"), [maybe, ["1 unsure", "5 unsure"], "nothing", "unsure"])
    check("it arrived", world.lua("answers = { 2 } show(send(1), send(1), queue())"), [maybe, "sent", "sent", ["5 unsure"]])
    check("nothing was sent", len(world.prompts()), before)
    check("again", world.lua("answers = { 1 } show(send(5), send(5), queue())")[1:], ["sent", "sent", []])
    check("once", world.prompts()[before:], [["w1:p1", "batch 5"]])


def once(world: World) -> None:
    check("twice", world.lua("show(send(1), send(1))"), ["sent", "sent"])
    check("the next editor", world.lua("show(send(1), queue())"), ["sent", []])
    check("sent once", world.prompts(), [["w1:p1", "batch 1"]])
    script = """
      while not vim.uv.fs_stat(vim.env.FAKES .. '/go') do vim.uv.sleep(1) end
      for n = 2, 9 do show(send(n)) end finish()
    """
    editors = [world.start(script, n) for n in (1, 2)]
    (world.dir / "go").touch()
    for n, editor in enumerate(editors, 1):
        world.result(editor, n)
    world.lua("show(flush())")
    text = "\n\n".join(text for _, text in world.prompts())
    check("two editors", sorted(text.split("\n\n")), [f"batch {n}" for n in range(1, 10)])
    [folder] = (world.dir / "home/.local/state/rvim/sessions").iterdir()
    check("for the user alone", {oct(path.stat().st_mode & 0o777) for path in (folder, *folder.iterdir())}, {"0o700", "0o600"})
    check("no text is left", [path.name for path in folder.glob("*.json*")], ["chosen.json"])


def other_session(world: World) -> None:
    pick = "get('choose', get('find', nil).sessions[1], nil)"
    for n, (what, other) in enumerate([("process", {"pid": 72}), ("terminal", {"terminal_id": "t2"}), ("tool", {"agent": "agy"})], 1):
        world.set()
        world.lua(pick)
        world.set([other])
        check(f"another {what}", world.lua(f"show(send({n}), get('find', nil).gone.state)"), ["queued ended", "ended"])
    known = {"kind": "id", "value": "A", "source": "herdr:claude", "agent": "claude"}
    world.set([{"agent_session": known}])
    world.lua(pick)
    world.set([{"agent_session": known | {"value": "B"}, "pid": 72}])
    check("another conversation", world.lua("show(send(4))"), ["queued ended"])
    world.set([{"agent_session": known, "pid": 72}])
    check("resumed in the same pane", world.lua("show(get('find', nil).session.state)"), ["waiting"])
    world.set([{"agent_session": known | {"value": "B"}}])
    ask = [ASK[0].replace("its state is not known", "this may be another conversation"), ASK[1]]
    check("cleared by the user", world.lua("answers = { 2 } show(send(4))"), [ask, "queued unknown"])
    # `find` and the first look see what the user chose. The look right before the sending does not.
    for n, (change, want) in enumerate([({"pid": 72}, "queued ended"), ({"agent_status": "blocked"}, "queued approval")], 5):
        world.set()
        world.lua(pick)
        world.set(change_after=2, change=change)
        check(f"in the last moment {change}", world.lua(f"show(send({n}))"), [want])
        check("looked again", len(list((world.dir / "home/.local/state/rvim/sessions").glob(f"*/{n}.1"))), 1)
    check("nothing was sent", world.prompts(), [])
    # Without the process nothing tells whether it is the same one.
    world.set()
    world.lua(pick)
    world.set([{"pid": None}])
    check("nobody knows", world.lua("answers = { 2 } show(send(8))"), [ask, "queued unknown"])
    world.set([{"pid": None, "agent_status": "working"}])
    check("but it works", world.lua("show(send(8))"), ["queued working"])
    check("still nothing", world.prompts(), [])


def versions(world: World) -> None:
    world.set(version="2.0.0", help="Usage: herdr agent prompt --to <TARGET>")
    got = world.lua("local s = get('send', 1, 'x', nil) show(word(s), s.message, queue())")
    check("another herdr", got, ["queued refused", "herdr 2.0.0 is not known, nothing is sent through it", ["1 queued"]])
    check("nothing was sent", world.prompts(), [])
    world.set(version="1.0.0")
    check("a new one with the same command", world.lua("show(flush())"), ["sent"])
    world.set(nonsense=True)
    check("nonsense", world.lua("local f = get('find', nil) show(#f.sessions, f.problems)"), [0, ["herdr gave an answer that is not known"]])
    world.set(server=False)
    check("no server", world.lua("local f = get('find', nil) show(#f.sessions, f.problems, send(2))"), [0, [], "queued ended"])


def finding(world: World) -> None:
    tree, other = world.dir / "tree", world.dir / "other"
    world.git("worktree", "add", "-q", str(tree))
    (world.root / "sub").mkdir()
    subprocess.run(["git", "init", "-q", str(other)], env=world.env, check=True, timeout=30)
    here = {"foreground_cwd": str(world.root / "sub")}
    there = {"terminal_id": "t0", "pane_id": "w1:p2", "foreground_cwd": str(tree), "agent": "agy", "pid": 5}
    elsewhere = {"terminal_id": "t3", "pane_id": "w1:p3", "foreground_cwd": str(other), "pid": 6}
    find = "local f = get('find', nil) show(vim.tbl_map(function(s) return s.pane end, f.sessions), f.session and f.session.pane or 'none')"
    world.set([elsewhere])
    check("another repository", world.lua(find), [[], "none"])
    check("no session", world.lua("show(send(1), queue())"), ["queued none", ["1 queued"]])
    world.set([there, elsewhere])
    check("a worktree", world.lua(find), [["w1:p2"], "w1:p2"])
    world.set([there, here, elsewhere])
    check("several", world.lua(find), [["w1:p1", "w1:p2"], "none"])
    check("no guess", world.lua("show(send(1))"), ["queued none"])
    [question, picked] = world.lua("answers = { 2 } show(get('select', nil).pane)")
    want = [f"claude (herdr w1:p1) [waiting] {world.root / 'sub'}", f"agy (herdr w1:p2) [waiting] {tree}", "Start claude", "Start codex"]
    check("the question", question, ["Session", want])
    check("picked", picked, "w1:p2")
    check("kept for the project", world.lua(find + " show(get('select', nil).pane)"), [["w1:p1", "w1:p2"], "w1:p2", "w1:p2"])
    check("another project has its own", world.lua(f"vim.cmd('silent edit {tree}/a.txt') " + find)[1], "none")
    check("cancelled", world.lua("show(get('select', { again = true }) == nil)")[1], True)
    world.set([here, elsewhere])
    check("the chosen one ended", world.lua(find + " show(f.gone.pane)"), [["w1:p1"], "none", "w1:p2"])
    # Without Git: the folder of the project and what is in it.
    plain = world.dir / "plain folder"
    (plain / "sub").mkdir(parents=True)
    world.set([{"foreground_cwd": str(plain / "sub")}, there | {"foreground_cwd": str(world.dir)}])
    check("no Git", world.lua(f"local f = get('find', {{ root = [[{plain}]] }}) show(f.root, #f.sessions)"), [str(plain), 1])


def text(world: World) -> None:
    given = r"'a\tb\r\n  c\27[201~\r!ls\0\7\8\127 \194\155x \195\188 한 \255'"
    check("cleaned", world.lua(f"show(send(1, {given}))"), ["sent"])
    check("what arrived", world.prompts(), [["w1:p1", "a\tb\n  c[201~!ls x ü 한 \N{REPLACEMENT CHARACTER}"]])
    for bad in ("", " \\n", "/clear", " !ls", "\\27/clear"):
        check(f"not a text: {bad}", world.lua(f"show((pcall(sessions.send, 2, '{bad}')))"), [False])
    check("long", world.lua("show(send(12, ('x'):rep(30000)))"), ["sent"])
    sent = world.prompts()[-1][1]
    assert "xxx" not in sent and len(sent) < 1000 and "batch 12" in sent, sent
    folder = str(world.root).replace("'", "'\\''")
    check("the command", sent.splitlines()[-1], f"cd '{folder}' && rvim --comments --batch 12")


def starting(world: World) -> None:
    inside = {"HERDR_ENV": "1", "HERDR_PANE_ID": "w1:p0"}
    world.set([])
    got = world.lua("local s = get('start', 'claude', nil) show(s.where, s.pane, s.state, s.conversation)", **inside)
    check("in a pane", got[:3], ["herdr", "w9:pN", "waiting"])
    [split], [start] = world.calls("herdr", "pane", "split"), world.calls("herdr", "agent", "start")
    check("the pane", split, ["--current", "--direction", "down", "--cwd", str(world.root), "--no-focus"])
    check("the agent", start, ["rvim-w9-pn", "--kind", "claude", "--pane", "w9:pN", "--", "--session-id", got[3]])
    assert len(got[3]) == 36, got
    # It ended; its conversation is known.
    world.set([])
    [question, resumed] = world.lua("answers = { 1 } show(get('select', nil).conversation)", **inside)
    check("the question", question[1], ["Go on with the claude session that ended", "Start claude", "Start codex"])
    check("resumed", (resumed, world.calls("herdr", "agent", "start")[-1][-2:]), (got[3], ["--resume", got[3]]))
    world.set([], not_ready=True)
    check("it asks something", world.lua("show(get('start', 'codex', nil).tool)", **inside), ["codex"])
    check("no arguments", world.calls("herdr", "agent", "start")[-1][-2:], ["--pane", "w9:pN"])
    check("not installed", world.lua("show(get('start', 'agy', nil))"), ["error: agy is not installed"])


ORDER = "local function order(o) vim.fn.writefile({ o }, vim.env.FAKES .. '/orders', 'a') end\n"


def terminal(world: World) -> None:
    """Without herdr. The agent runs in the editor, and its hooks tell what it does."""
    got = world.lua(ORDER + r"""
      local function reaches(state)
        vim.wait(10000, function() return sessions.status().session.state == state end, 5)
        show(sessions.status().session.state)
      end
      local events = {}
      vim.api.nvim_create_autocmd('User', { pattern = 'RvimSession', callback = function(a)
        if events[#events] ~= a.data.session.state then events[#events + 1] = a.data.session.state end
      end })
      local window = vim.api.nvim_get_current_win()
      show(sessions.status() == nil)
      local s = get('start', 'claude', nil)
      show({ s.where, vim.bo[s.buf].buftype, window == vim.api.nvim_get_current_win() })
      reaches 'waiting'
      show(sessions.status().session.conversation == s.conversation)
      show(send(1, 'if x:\n\ty()'))
      reaches 'working'
      show(send(2))
      order 'approve' reaches 'approval'
      show(send(3), queue(), sessions.status().queued)
      order 'stop' reaches 'waiting'
      show(flush())
      reaches 'working'
      order 'exit' reaches 'ended'
      show(send(4), events)
    """)
    check("the terminal", got[:4], [True, ["terminal", "terminal", True], "waiting", True])
    check("the states", got[4:10], ["sent", "working", "queued working", "approval", "queued approval", ["2 queued", "3 queued"]])
    check("the end", got[10:-1], [2, "waiting", "sent", "working", "ended", "queued ended"])
    check("the events", got[-1][-6:], ["waiting", "working", "approval", "waiting", "working", "ended"])
    check("typed", world.calls("typed"), [["\x1b[200~if x:\n\ty()\x1b[201~\r"], ["\x1b[200~batch 2\n\nbatch 3\x1b[201~\r"]])


def told_while_sending(world: World) -> None:
    """The agent works before the sending ends. The state that was read before does not come back."""
    (world.dir / "early").touch()
    got = world.lua(r"""
      local events = {}
      vim.api.nvim_create_autocmd('User', { pattern = 'RvimSession', callback = function(a)
        if events[#events] ~= a.data.session.state then events[#events + 1] = a.data.session.state end
      end })
      get('start', 'claude', nil)
      local function state() return sessions.status().session.state end
      vim.wait(10000, function() return state() == 'waiting' end, 5)
      show(send(1))
      vim.wait(3000, function() return state() == 'working' end, 5)
      vim.wait(300)
      show(state(), vim.list_slice(events, #events - 1))
    """)
    check("told while sending", got, ["sent", "working", ["waiting", "working"]])


def cleared(world: World) -> None:
    """The user begins another conversation in the session."""
    got = world.lua(ORDER + r"""
      local s = get('start', 'claude', nil)
      vim.wait(10000, function() return sessions.status().session.state == 'waiting' end, 5)
      order 'clear'
      vim.wait(10000, function() return sessions.status().session.state == 'unknown' end, 5)
      answers = { 2, 1 }
      show(send(1), send(1))
      vim.wait(10000, function() return sessions.status().session.state == 'working' end, 5)
      order 'stop'
      vim.wait(10000, function() return sessions.status().session.state == 'waiting' end, 5)
      show(sessions.status().session.conversation, send(2))
    """)
    ask = ["claude (terminal 2): this may be another conversation. Send now?", ASK[1]]
    got[0][0] = got[1][0] = re.sub(r' ".*" ', " ", got[0][0])
    check("another conversation", got, [ask, ask, "queued unknown", "sent", "the next one", "sent"])


def cleared_while_sending(world: World) -> None:
    """The user says that the other conversation is the right one, and the agent works, or is done, before the sending ends."""
    for is_quick, place in ((False, world), (True, World(world.dir.with_name("cleared_and_done"), with_herdr=False))):
        (place.dir / "early").touch()
        got = place.lua(ORDER + r"""
          local function reaches(state)
            vim.wait(10000, function() return sessions.status().session.state == state end, 5)
          end
          get('start', 'claude', nil)
          reaches 'waiting'
          order 'clear'
          reaches 'unknown'
          if vim.env.QUICK == '1' then
            vim.api.nvim_create_autocmd('User', { pattern = 'RvimSession', callback = function(a)
              if a.data.session.state == 'working' then order 'stop' return true end
            end })
          end
          answers = { 1 }
          show(send(1), sessions.status().session.conversation)
          if vim.env.QUICK ~= '1' then
            reaches 'working'
            order 'stop'
          end
          reaches 'waiting'
          show(sessions.status().session.state, send(2))
        """, QUICK="1" if is_quick else "0")
        got[0][0] = re.sub(r' ".*" ', " ", got[0][0])
        ask = ["claude (terminal 2): this may be another conversation. Send now?", ASK[1]]
        check(f"accepted while sending, done at once: {is_quick}", got, [ask, "sent", "the next one", "waiting", "sent"])


def terminal_of_the_user(world: World) -> None:
    """One that the user started in a shell: nothing tells its state, and it has to be in the foreground."""
    got = world.lua(ORDER + r"""
      vim.cmd('split | terminal')
      vim.api.nvim_chan_send(vim.bo.channel, 'claude\r')
      vim.wait(10000, function() return vim.uv.fs_stat(vim.env.FAKES .. '/claude-ready') ~= nil end)
      vim.cmd('wincmd p')
      local f = get('find', nil)
      show(#f.sessions, f.session.tool, f.session.state)
      answers = { 1 }
      show(send(7))
      vim.wait(300)
      order 'suspend'
      show(vim.wait(10000, function() return #get('find', nil).sessions == 0 end), send(8))
    """, SHELL="/bin/sh")
    check("in a shell", got[:3] + got[4:5], [1, "claude", "unknown", "sent"])
    check("only in the foreground", got[5:], [True, "queued ended"])
    check("typed", world.calls("typed"), [["\x1b[200~batch 7\x1b[201~\r"]])


def codex(world: World) -> None:
    world.set([])
    choose = "get('choose', { tool = 'codex', where = 'codex', conversation = 'abc' }, nil) "
    check("queued by codex", world.lua(choose + "show(send(1), send(2), get('find', nil).session.conversation)"), ["sent", "sent", "abc"])
    check("the calls", world.calls("codex"), [["queue", "--thread", "abc", "--message", f"batch {n}"] for n in (1, 2)])
    for n, (code, want) in enumerate([("2", "queued refused"), ("1", "unsure")], 3):
        got = world.lua(f"local s = get('send', {n}, 'x', nil) show(s.message, word(s))", CODEX_CODE=code)
        check(f"codex ends with {code}", got, ["fake words", want])
    check("no conversation", world.lua("show((pcall(sessions.choose, { tool = 'codex', where = 'codex' })))"), [False])


def input_goes_on(world: World) -> None:
    world.set(slow=1)
    got = world.lua("""
      local longest, last = 0, vim.uv.hrtime()
      local timer = vim.uv.new_timer()
      timer:start(0, 1, vim.schedule_wrap(function()
        longest, last = math.max(longest, vim.uv.hrtime() - last), vim.uv.hrtime()
      end))
      show(send(1))
      timer:close()
      show(longest / 1e6 < 500)
    """)
    check("the editor goes on while herdr is slow", got, ["sent", True])
    # The state follows herdr without a look at it again and again.
    world.set()
    waits = len(world.calls("herdr", "agent", "wait"))
    editor = world.start("""
      get('find', nil)
      vim.wait(20000, function() return sessions.status().session.state == 'approval' end, 5)
      show(sessions.status().session.state)
      vim.wait(300)
      finish()
    """)
    wait_for("wait", lambda: len(world.calls("herdr", "agent", "wait")) > waits)
    lists = len(world.calls("herdr", "agent", "list"))
    world.set([{"agent_status": "blocked"}])
    check("the state", world.result(editor), ["approval"])
    more = len(world.calls("herdr", "agent", "list")) - lists
    assert more <= 3, f"herdr was asked {more} times"


def removing(world: World) -> None:
    world.set([{"agent_status": "working"}])
    got = world.lua("""
      show(send(1), send(2))
      show(get('remove', 1, false, nil) == nil, get('remove', 2, true, nil) == nil, queue())
      show(get('remove', 2, true, nil), send(2), send(1), queue())
    """)
    check("removed", got[2:], [True, True, [], "error: batch 2 is not in the queue", "sent", "queued working", ["1 queued"]])
    check("nothing was sent", world.prompts(), [])


CASES = [not_loaded, states, refusal, end_while_sending, once, other_session, versions, finding, text, starting, terminal,
         told_while_sending, cleared, cleared_while_sending, terminal_of_the_user, codex, input_goes_on, removing]

WITHOUT_HERDR = (terminal, told_while_sending, cleared, cleared_while_sending, terminal_of_the_user)


def main() -> None:
    only = sys.argv[2:]
    with tempfile.TemporaryDirectory(prefix="rvim-sessions-") as directory:
        for case in CASES:
            if not only or case.__name__ in only:
                case(World(Path(directory) / case.__name__, with_herdr=case not in WITHOUT_HERDR))
                print(f"ok {case.__name__}", flush=True)


main()
