#!/usr/bin/env python3
"""A crash loses no edit of a large file: :recover gives the buffer text back.

The swap file of a buffer over the large-file threshold was an empty stub, so :recover after a
crash gave one empty line. Every case edits a file, ends the editor with a signal, and recovers in
a new one. The recovered text must be the text of the buffer; the messages, the options and the
"swap file found" dialog must be those of nvim 0.12.6. Each of the two editors must also recover
the swap file of the other.
Usage: large_file_crash_recovery_parity.py [rvi-binary]
"""
from __future__ import annotations

import os
import re
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from _editor_env import editor_env, runtime_for

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", str(Path.home() / ".local/opt/nvim-0.12.6/bin/nvim")))
LINES = [f"line {i} the quick brown \u00e9\ud55c\uae00 fox" for i in range(1, 6001)]
TEXT = "".join(line + "\n" for line in LINES).encode()
SHORT = "".join(f"{i % 10}\n" for i in range(60000)).encode()
WIDE = b"".join(b"%d " % i + b"w" * 30000 + b"\n" for i in range(40))


@dataclass
class Case:
    name: str
    edit: str
    text: bytes = TEXT
    end: str = "KILL"
    # Wait until the editor has written its swap file by itself.
    sync: bool = True
    options: str = "updatetime=50"
    # What happens to the file between the crash and :recover.
    then: str = ""
    # The recovered text is the text of the buffer.
    whole: bool = True
    # nvim loses the last line changed in place if no other command found its block again.
    nvim_whole: bool = True
    keep: list[str] = field(default_factory=list)


HEAD = "call setline(1, 'HEAD')"
MIDDLE = "call setline(3000, 'MIDDLE')"
TAIL = "call setline('$', 'TAIL')"
INSERT = "call append(0, 'first') | call append(3000, map(range(3000), '\"new \" .. v:val')) | call append('$', 'last')"
DELETE = "1delete | 2000,4500delete | $delete"
REPLACE = "100,5900s/quick/SLOW/"
SCATTER = "execute 'global/[05] the/s/$/ edited/'"
ALL = f"{INSERT} | {HEAD} | {MIDDLE} | {TAIL} | 4000,4100delete | {SCATTER}"

CASES = [
    Case("unmodified", ""),
    Case("head", HEAD),
    Case("middle", MIDDLE),
    Case("tail", TAIL),
    Case("insert", INSERT),
    Case("delete", DELETE),
    Case("delete all", "%delete"),
    Case("replace", REPLACE),
    Case("replace all", "%s/^/x/"),
    Case("scatter", SCATTER),
    Case("move", "10,2000move $ | 1,5copy 3000 | sort"),
    Case("everything", ALL),
    Case("undo", f"{ALL} | silent undo"),
    Case("undo and redo", f"{DELETE} | silent undo | silent undo | silent redo"),
    Case("typed", 'call feedkeys("ihello\\<CR>world\\<Esc>3000Gddp", "tx")'),
    Case("syncs between edits", f"{HEAD} | sleep 200m | {INSERT} | sleep 200m | {DELETE} | sleep 200m | {SCATTER}"),
    Case("write", f"{ALL} | write"),
    Case("write and edit", f"{INSERT} | write | {DELETE} | {SCATTER}"),
    Case("write twice", f"{INSERT} | write | {DELETE} | write | {HEAD}"),
    Case("write copy", f"{INSERT} | set backupcopy=yes | write | {DELETE}"),
    Case("write without backup", f"{INSERT} | set nowritebackup | write | {DELETE}"),
    Case("write elsewhere", f"{INSERT} | write g | {DELETE}"),
    Case("saveas", f"{INSERT} | saveas! f | {DELETE}"),
    Case("preserve", f"{ALL} | preserve", sync=False),
    Case("preserve and edit", f"{INSERT} | preserve | {DELETE} | {SCATTER}"),
    Case("preserve then lose the file", f"{ALL} | preserve", sync=False, then="rm f"),
    Case("file changed before the edit", f"call system('echo more >> f; touch -t 203001010000 f') | {ALL}"),
    Case("file truncated before the edit", f"call system(': > f; touch -t 203001010000 f') | {ALL}"),
    Case("file removed before the edit", f"call system('rm f') | {ALL}"),
    Case("new swap file", f"{INSERT} | sleep 200m | set noswapfile | {DELETE} | set swapfile | {HEAD}"),
    Case("renamed", f"{INSERT} | sleep 200m | file g | {DELETE}"),
    Case("SIGTERM", ALL, end="TERM", sync=False),
    Case("SIGHUP", ALL, end="HUP", sync=False),
    Case("SIGTERM unmodified", "", end="TERM", sync=False, whole=False),
    Case("SIGTERM after write", f"{INSERT} | write | {DELETE}", end="TERM", sync=False),
    Case("updatecount", f'{ALL} | set updatecount=1 | call feedkeys("Ga1234567890\\<Esc>", "tx")',
         options="updatetime=60000"),
    Case("no sync yet", "", options="updatetime=60000", sync=False, whole=False),
    Case("no swap file", ALL, options="noswapfile", sync=False, whole=False),
    Case("updatecount 0", ALL, options="updatecount=0", sync=False, whole=False),
    Case("touched after the crash", ALL, then="touch -t 203001010000 f"),
    Case("extended after the crash", ALL, then="echo more >> f; touch -t 203001010000 f"),
    Case("truncated after the crash", ALL, then=": > f; touch -t 203001010000 f", whole=False, keep=["HEAD", "MIDDLE", "new 7"]),
    Case("removed after the crash", ALL, then="rm f", whole=False, keep=["HEAD", "MIDDLE", "new 7"]),
    Case("no eol", ALL, text=TEXT[:-1]),
    Case("no eol, unmodified", "", text=TEXT[:-1]),
    Case("no eol, tail", f"{TAIL} | write | {MIDDLE}", text=TEXT[:-1]),
    Case("crlf", ALL, text=TEXT.replace(b"\n", b"\r\n")),
    Case("crlf, scatter", SCATTER, text=TEXT.replace(b"\n", b"\r\n")),
    Case("crlf to unix", f"{INSERT} | set fileformat=unix | write | {DELETE}", text=TEXT.replace(b"\n", b"\r\n")),
    Case("bom", ALL, text=b"\xef\xbb\xbf" + TEXT),
    Case("latin1", ALL, text=TEXT.decode().encode("latin1", "replace")),
    Case("short lines", "execute 'global/7/s/$/x/'", text=SHORT),
    Case("wide lines", "20copy 30 | 5s/$/end/ | 7delete", text=WIDE, nvim_whole=False),
]

EDIT = """
edit f
{edit}
call writefile(getline(1, '$'), 'truth')
call writefile([swapname('%')], 'ready')
lua << trim END
  -- The swap file is written when the editor has been idle for 'updatetime', maybe in several steps.
  -- The same event loop runs this timer, so its turns count what the editor had time for, however
  -- slow the machine is.
  local swap, last, same = vim.fn.swapname('%'), nil, 0
  local timer = vim.uv.new_timer()
  timer:start(0, 20, function()
    local stat = vim.uv.fs_stat(swap)
    local now = stat and ('%d.%d %d'):format(stat.mtime.sec, stat.mtime.nsec, stat.size)
    same = now and now == last and same + 1 or 0
    last = now
    if same == 25 then
      timer:close()
      vim.uv.fs_close(vim.uv.fs_open('idle', 'w', 420))
    end
  end)
END
"""

RECOVER = """
redir => g:messages
silent! {command}
redir END
call writefile(split(g:messages, "\\n") + ['ff=' .. &ff .. ' fenc=' .. &fenc .. ' mod=' .. &mod
      \\ .. ' name=' .. expand('%') .. ' err=' .. v:errmsg], 'messages')
call writefile(getline(1, '$'), 'recovered')
silent! write
call writefile(readfile('{name}', 'b'), 'written', 'b')
qall!
"""


def normal(text: str, directory: Path) -> str:
    for path in (os.path.realpath(directory), str(directory)):
        text = text.replace(path, "DIR").replace(path.replace("/", "%"), "DIR")
    text = re.sub(r"dated: .*|process ID: \d+.*|modified on .*", "WHEN", text)
    return re.sub(r"\r| +$", "", text, flags=re.M)


def open_dialog(command: list[str], directory: Path, env: dict) -> bytes:
    """What a second editor prints; it stops at the prompt if there is a swap file."""
    with subprocess.Popen([*command, "-c", "qall!"], cwd=directory, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) as editor:
        shown = b""
        while part := os.read(editor.stderr.fileno(), 65536):
            shown += part
            if shown.rstrip().endswith(b"bort:"):
                break
        editor.kill()
    return shown


def run(binary: Path, other: Path, case: Case, directory: Path) -> dict:
    (directory / "swap").mkdir(parents=True)
    (directory / "f").write_bytes(case.text)
    env = editor_env(binary, RVIM_LARGE_FILE_THRESHOLD="65536", XDG_STATE_HOME=str(directory),
               XDG_CONFIG_HOME=str(directory), LC_ALL="en_US.UTF-8")
    base = [str(binary), "-u", "NONE", "-i", "NONE", "--headless",
            "--cmd", f"set directory={directory}/swap// fileencodings=ucs-bom,utf-8,latin1"]

    def script(name: str, body: str) -> list[str]:
        (directory / name).write_text(body)
        return [*base, "-S", name]

    editor = subprocess.Popen(
        [*script("edit.vim", EDIT.format(edit=case.edit)), "--cmd", f"set {case.options}"],
        cwd=directory, env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        limit = time.time() + 60
        while not (directory / ("idle" if case.sync else "ready")).exists() and time.time() < limit:
            time.sleep(0.01)
        editor.send_signal(getattr(signal, "SIG" + case.end))
        editor.wait(60)
    finally:
        editor.kill()
        editor.wait()
    if case.then:
        subprocess.run(["sh", "-c", case.then], cwd=directory, check=True)
    name = "g" if case.name == "renamed" else "f"
    # The other editor first: what it writes is replaced by the recovery under test.
    script("recover.vim", RECOVER.format(command=f"recover {name}", name=name))
    disk = directory / name
    original = (disk.read_bytes(), disk.stat()) if disk.exists() else None
    for editor in (other, binary):
        subprocess.run([str(editor), *base[1:], "-S", "recover.vim"], cwd=directory,
                       env=env | {"VIMRUNTIME": str(runtime_for(editor))},
                       stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False)
        if editor is other and (directory / "recovered").exists():
            (directory / "recovered").replace(directory / "recovered_by_other")
        # Both recoveries, and the dialog below, get the file as the crash left it.
        disk.unlink(missing_ok=True)
        if original:
            disk.write_bytes(original[0])
            os.utime(disk, ns=(original[1].st_atime_ns, original[1].st_mtime_ns))

    # Last: opening a file deletes the swap file of an unmodified buffer.
    dialog = open_dialog([*base, name], directory, env)

    def lines(file: str) -> list[str]:
        path = directory / file
        return path.read_text("utf-8", "replace").split("\n")[:-1] if path.exists() else ["<none>"]

    return {
        "truth": lines("truth"),
        "recovered": lines("recovered"),
        "written": (directory / "written").read_bytes().splitlines() if (directory / "written").exists() else [],
        "recovered_by_other": lines("recovered_by_other"),
        "messages": [normal(line, directory) for line in lines("messages")],
        "dialog": normal(dialog.decode("utf-8", "replace"), directory),
    }


def difference(left: list[str], right: list[str]) -> str:
    at = next((i for i, (a, b) in enumerate(zip(left, right)) if a != b), min(len(left), len(right)))
    return f"{len(left)} and {len(right)} lines, first difference at {at + 1}: {left[at:at + 2]} {right[at:at + 2]}"[:400]


def check(binary: Path, case: Case, directory: Path) -> list[str]:
    nvim = run(ORACLE, binary, case, directory / "nvim")
    rvim = run(binary, ORACLE, case, directory / "rvim")
    problems = []
    if rvim["truth"] != nvim["truth"]:
        problems.append("buffer text: " + difference(nvim["truth"], rvim["truth"]))
    if case.whole and rvim["recovered"] != rvim["truth"]:
        problems.append("recovered text: " + difference(rvim["truth"], rvim["recovered"]))
    if case.whole and case.nvim_whole and nvim["recovered"] != nvim["truth"]:
        problems.append("nvim recovered: " + difference(nvim["truth"], nvim["recovered"]))
    if not case.whole and not case.keep and rvim["recovered"] != nvim["recovered"]:
        problems.append("recovered text: " + difference(nvim["recovered"], rvim["recovered"]))
    for editor, result in (("rvim", rvim), ("nvim", nvim)):
        if result["recovered_by_other"] != result["recovered"]:
            problems.append(f"{editor} swap file in the other editor: "
                            + difference(result["recovered"], result["recovered_by_other"]))
    # ":write" after the recovery: the text, or for a recovery without text what nvim leaves.
    if rvim["written"] != nvim["written"] and case.nvim_whole and not case.keep:
        problems.append("file written after the recovery: " + difference(nvim["written"], rvim["written"]))
    problems += [f"lost {line!r}" for line in case.keep if line not in rvim["recovered"]]
    for key in ("messages", "dialog"):
        if rvim[key] != nvim[key]:
            problems.append(f"{key}:\n  nvim {nvim[key]!r}\n  rvim {rvim[key]!r}")
    return problems


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "rvim").resolve()
    only = sys.argv[2] if len(sys.argv) > 2 else ""
    cases = [c for c in CASES if only in c.name]
    failed = 0
    with tempfile.TemporaryDirectory(prefix="large-crash-") as scratch, ThreadPoolExecutor(4) as pool:
        jobs = [pool.submit(check, binary, case, Path(scratch) / str(i)) for i, case in enumerate(cases)]
        for case, job in zip(cases, jobs):
            problems = job.result()
            failed += bool(problems)
            for problem in problems:
                print(f"FAIL {case.name}: {problem}")
    print(f"large_file_crash_recovery_parity: {len(cases) - failed}/{len(cases)} passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
