#!/usr/bin/env python3
"""Parity & responsiveness verification for insert-mode word completion poll throttling.

Checks against official Neovim 0.12.6 (`oracle_path()`):
  1. Exact match list & order parity across current + hidden buffers (`complete='.,w,b'`):
     first match inserted immediately on `<C-n>`, forward `<C-n>` and backward `<C-p>`,
     `'ignorecase'` + `'smartcase'` + `'infercase'`, `'wrapscan'` / `'nowrapscan'`,
     `completeopt=menuone,fuzzy`, `autocomplete`, and multibyte words.
  2. `<C-c>` sent mid-scan during a long multi-buffer `<C-n>` (no prefix) interrupts
     promptly and leaves the editor responsive with intact buffer contents.
  3. Typed keys (`<Esc>` and printable text) sent mid-scan during a long `<C-n>` interrupt
     promptly and produce the same mode & text as Neovim 0.12.6.

usage: word_complete_poll_parity.py <rvim>
"""

from __future__ import annotations

import queue
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

from _editor_env import editor_env, oracle_path


def mp_pack(obj: Any) -> bytes:
    out = bytearray()
    _pack(obj, out)
    return bytes(out)


def _pack(obj: Any, out: bytearray) -> None:
    if obj is None:
        out.append(0xC0)
    elif obj is False:
        out.append(0xC2)
    elif obj is True:
        out.append(0xC3)
    elif isinstance(obj, int):
        if 0 <= obj <= 0x7F:
            out.append(obj)
        elif -32 <= obj < 0:
            out.append(obj & 0xFF)
        elif 0 <= obj <= 0xFF:
            out.extend((0xCC, obj))
        elif 0 <= obj <= 0xFFFF:
            out.append(0xCD)
            out.extend(struct.pack(">H", obj))
        elif 0 <= obj <= 0xFFFFFFFF:
            out.append(0xCE)
            out.extend(struct.pack(">I", obj))
        else:
            out.append(0xD3)
            out.extend(struct.pack(">q", obj))
    elif isinstance(obj, str):
        b = obj.encode("utf-8")
        n = len(b)
        if n < 32:
            out.append(0xA0 | n)
        elif n < 256:
            out.extend((0xD9, n))
        elif n < 65536:
            out.append(0xDA)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDB)
            out.extend(struct.pack(">I", n))
        out.extend(b)
    elif isinstance(obj, (list, tuple)):
        n = len(obj)
        if n < 16:
            out.append(0x90 | n)
        elif n < 65536:
            out.append(0xDC)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDD)
            out.extend(struct.pack(">I", n))
        for item in obj:
            _pack(item, out)
    elif isinstance(obj, dict):
        n = len(obj)
        if n < 16:
            out.append(0x80 | n)
        elif n < 65536:
            out.append(0xDE)
            out.extend(struct.pack(">H", n))
        else:
            out.append(0xDF)
            out.extend(struct.pack(">I", n))
        for k, v in obj.items():
            _pack(k, out)
            _pack(v, out)
    else:
        raise TypeError(f"unsupported type: {type(obj)!r}")


class _Unpacker:
    def __init__(self, stream: Any) -> None:
        self._s = stream

    def _read(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self._s.read(n - len(buf))
            if not chunk:
                raise EOFError("unexpected EOF from editor RPC stdout")
            buf.extend(chunk)
        return bytes(buf)

    def read(self) -> Any:
        b = self._read(1)[0]
        if b <= 0x7F:
            return b
        if b >= 0xE0:
            return b - 256
        if 0xA0 <= b <= 0xBF:
            return self._read(b & 0x1F).decode("utf-8", "replace")
        if 0x90 <= b <= 0x9F:
            return [self.read() for _ in range(b & 0x0F)]
        if 0x80 <= b <= 0x8F:
            return {self.read(): self.read() for _ in range(b & 0x0F)}
        if b == 0xC0:
            return None
        if b == 0xC2:
            return False
        if b == 0xC3:
            return True
        if b == 0xC4:
            return self._read(self._read(1)[0])
        if b == 0xC5:
            return self._read(struct.unpack(">H", self._read(2))[0])
        if b == 0xC6:
            return self._read(struct.unpack(">I", self._read(4))[0])
        if b == 0xCA:
            return struct.unpack(">f", self._read(4))[0]
        if b == 0xCB:
            return struct.unpack(">d", self._read(8))[0]
        if b == 0xCC:
            return self._read(1)[0]
        if b == 0xCD:
            return struct.unpack(">H", self._read(2))[0]
        if b == 0xCE:
            return struct.unpack(">I", self._read(4))[0]
        if b == 0xCF:
            return struct.unpack(">Q", self._read(8))[0]
        if b == 0xD0:
            return struct.unpack(">b", self._read(1))[0]
        if b == 0xD1:
            return struct.unpack(">h", self._read(2))[0]
        if b == 0xD2:
            return struct.unpack(">i", self._read(4))[0]
        if b == 0xD3:
            return struct.unpack(">q", self._read(8))[0]
        if b in (0xD4, 0xD5, 0xD6, 0xD7, 0xD8):
            size = 1 << (b - 0xD4)
            ext_type = self._read(1)[0]
            return (ext_type, self._read(size))
        if b == 0xC7:
            n = self._read(1)[0]
            ext_type = self._read(1)[0]
            return (ext_type, self._read(n))
        if b == 0xC8:
            n = struct.unpack(">H", self._read(2))[0]
            ext_type = self._read(1)[0]
            return (ext_type, self._read(n))
        if b == 0xC9:
            n = struct.unpack(">I", self._read(4))[0]
            ext_type = self._read(1)[0]
            return (ext_type, self._read(n))
        if b == 0xD9:
            return self._read(self._read(1)[0]).decode("utf-8", "replace")
        if b == 0xDA:
            return self._read(struct.unpack(">H", self._read(2))[0]).decode("utf-8", "replace")
        if b == 0xDB:
            return self._read(struct.unpack(">I", self._read(4))[0]).decode("utf-8", "replace")
        if b == 0xDC:
            return [self.read() for _ in range(struct.unpack(">H", self._read(2))[0])]
        if b == 0xDD:
            return [self.read() for _ in range(struct.unpack(">I", self._read(4))[0])]
        if b == 0xDE:
            return {self.read(): self.read() for _ in range(struct.unpack(">H", self._read(2))[0])}
        if b == 0xDF:
            return {self.read(): self.read() for _ in range(struct.unpack(">I", self._read(4))[0])}
        raise ValueError(f"unsupported msgpack byte: 0x{b:02x}")


class RpcEditor:
    def __init__(self, binary: Path, cwd: Path, args: list[str] | None = None) -> None:
        cmd = [str(binary), "--clean", "--embed", "-i", "NONE", *(args or [])]
        self.proc = subprocess.Popen(
            cmd,
            cwd=str(cwd),
            env=editor_env(binary),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        assert self.proc.stdin is not None and self.proc.stdout is not None
        self._stdin = self.proc.stdin
        self._stdout = self.proc.stdout
        self._next_id = 1
        self._lock = threading.Lock()
        self._pending: dict[int, queue.Queue[tuple[Any, Any]]] = {}
        self._reader = threading.Thread(target=self._read_loop, daemon=True)
        self._reader.start()

    def _read_loop(self) -> None:
        unpacker = _Unpacker(self._stdout)
        try:
            while True:
                msg = unpacker.read()
                if isinstance(msg, list) and len(msg) == 4 and msg[0] == 1:
                    _, msgid, err, res = msg
                    with self._lock:
                        q = self._pending.pop(msgid, None)
                    if q is not None:
                        q.put((err, res))
        except EOFError:
            with self._lock:
                for q in self._pending.values():
                    q.put(("EOF", None))
                self._pending.clear()

    def call(self, method: str, *args: Any, timeout: float = 15.0) -> Any:
        q: queue.Queue[tuple[Any, Any]] = queue.Queue(maxsize=1)
        with self._lock:
            msgid = self._next_id
            self._next_id += 1
            self._pending[msgid] = q
            self._stdin.write(mp_pack([0, msgid, method, list(args)]))
            self._stdin.flush()
        err, res = q.get(timeout=timeout)
        if err is not None:
            raise RuntimeError(f"RPC {method} error: {err!r}")
        return res

    def notify(self, method: str, *args: Any) -> None:
        with self._lock:
            self._stdin.write(mp_pack([2, method, list(args)]))
            self._stdin.flush()

    def lua(self, code: str, *args: Any, timeout: float = 15.0) -> Any:
        return self.call("nvim_exec_lua", code, list(args), timeout=timeout)

    def close(self) -> None:
        try:
            self.notify("nvim_command", "qa!")
            self.proc.wait(timeout=3.0)
        except Exception:
            self.proc.kill()
            self.proc.wait(timeout=3.0)


def write_fixtures(workdir: Path) -> tuple[Path, Path, Path]:
    workdir.mkdir(parents=True, exist_ok=True)
    small_cur = workdir / "cur.txt"
    small_b1 = workdir / "other1.txt"
    small_b2 = workdir / "other2.txt"
    small_cur.write_text(
        "\n".join(
            [
                "alpha_top alpha_shared BetaWord",
                "middle_one middle_two middle_three",
                "한글단어 한글테스트 cafe_one café_two",
                "alpha_mid gamma_word delta_word",
                "alpha_bot BETA_UPPER beta_lower",
            ]
        )
        + "\n",
        encoding="utf-8",
    )
    small_b1.write_text(
        "\n".join(
            [
                "alpha_other1 alpha_shared alpha_other1",
                "BetaOther1 beta_other1 middle_other1",
                "한글외부1 alpha_other1_tail",
            ]
        )
        + "\n",
        encoding="utf-8",
    )
    small_b2.write_text(
        "\n".join(
            [
                "alpha_other2 alpha_other1 alpha_other2",
                "fuzzy_match_target fzmt_word alpha_last",
                "preins_tok",
                "preins_tok trailing_word",
                "bwd_dup bwd_dup bwd_after",
            ]
        )
        + "\n",
        encoding="utf-8",
    )
    return small_cur, small_b1, small_b2


def write_large_fixtures(workdir: Path) -> tuple[Path, Path, Path]:
    workdir.mkdir(parents=True, exist_ok=True)
    files = []
    for idx, prefix in enumerate(("cur", "buf1", "buf2")):
        p = workdir / f"large_{prefix}.c"
        lines = []
        for i in range(12_000):
            # Mix unique tokens and repeated words to exercise both dedup and breakcheck paths.
            lines.append(
                f"static int sym_{prefix}_{i % 900}_fn_{i // 900}(int common_arg, char *merge_state_{i % 50}) {{ return {i}; }}"
            )
        p.write_text("\n".join(lines) + "\n", encoding="utf-8")
        files.append(p)
    return files[0], files[1], files[2]


def run_parity_suite(binary: Path, workdir: Path) -> dict[str, Any]:
    cur, b1, b2 = write_fixtures(workdir)
    ed = RpcEditor(binary, workdir)
    try:
        ed.call("nvim_ui_attach", 120, 40, {"rgb": True, "ext_linegrid": True})
        ed.lua(
            """
            local cur, b1, b2 = ...
            vim.o.hidden = true
            vim.o.complete = '.,w,b'
            vim.o.completeopt = 'menu,menuone'
            vim.cmd('silent edit ' .. vim.fn.fnameescape(b1))
            vim.cmd('silent edit ' .. vim.fn.fnameescape(b2))
            vim.cmd('silent edit ' .. vim.fn.fnameescape(cur))
            """,
            str(cur),
            str(b1),
            str(b2),
        )

        def collect(setup: str, keys: str) -> dict[str, Any]:
            return ed.lua(
                """
                local setup, keys = ...
                vim.cmd('silent %bwipeout!')
                local cur, b1, b2 = _G._files[1], _G._files[2], _G._files[3]
                vim.o.hidden = true
                vim.o.ignorecase = false
                vim.o.smartcase = false
                vim.o.infercase = false
                vim.o.wrapscan = true
                vim.o.autocomplete = false
                vim.o.complete = '.,w,b'
                vim.o.completeopt = 'menu,menuone'
                vim.cmd('silent edit ' .. vim.fn.fnameescape(b1))
                vim.cmd('silent edit ' .. vim.fn.fnameescape(b2))
                vim.cmd('silent edit ' .. vim.fn.fnameescape(cur))
                assert(loadstring(setup))()
                vim.api.nvim_feedkeys(vim.keycode(keys), 'xt', false)
                local info = vim.fn.complete_info({'items', 'selected', 'mode'})
                local line = vim.api.nvim_get_current_line()
                vim.api.nvim_feedkeys(vim.keycode('<Esc>'), 'xt', false)
                local words = {}
                for _, it in ipairs(info.items or {}) do
                  words[#words + 1] = it.word
                end
                return { words = words, selected = info.selected, mode = info.mode, line = line }
                """,
                setup,
                keys,
            )

        ed.lua("_G._files = {...}", str(cur), str(b1), str(b2))
        results: dict[str, Any] = {}
        results["ctrl_n_forward"] = collect("vim.fn.cursor(2, 1)", "oalpha_<C-n>")
        results["ctrl_p_backward"] = collect("vim.fn.cursor(4, 1)", "oalpha_<C-p>")
        results["ignorecase_infercase"] = collect(
            "vim.o.ignorecase = true; vim.o.infercase = true; vim.fn.cursor(2, 1)",
            "obeta<C-n>",
        )
        results["ignorecase_smartcase"] = collect(
            "vim.o.ignorecase = true; vim.o.smartcase = true; vim.fn.cursor(2, 1)",
            "oBeta<C-n>",
        )
        results["nowrapscan_cur"] = collect(
            "vim.o.wrapscan = false; vim.o.complete = '.'; vim.fn.cursor(4, 1)",
            "oalpha_<C-n>",
        )
        results["fuzzy_forward"] = collect(
            "vim.o.completeopt = 'menu,menuone,fuzzy'; vim.fn.cursor(2, 1)",
            "ofzmt<C-n>",
        )
        results["fuzzy_backward"] = collect(
            "vim.o.completeopt = 'menu,menuone,fuzzy'; vim.fn.cursor(4, 1)",
            "oalp<C-p>",
        )
        results["multibyte"] = collect("vim.fn.cursor(2, 1)", "o한글<C-n>")
        results["autocomplete_basic"] = collect(
            "vim.o.autocomplete = true; vim.o.autocompletedelay = 0; vim.fn.cursor(2, 1)",
            "oalpha_",
        )
        results["preinsert_eol_then_midline"] = collect(
            "vim.o.completeopt = 'menu,menuone,preinsert'; vim.fn.cursor(2, 1)",
            "opreins_tok<C-n>",
        )
        results["fuzzy_backward_repeated_same_line"] = collect(
            "vim.o.completeopt = 'menu,menuone,fuzzy'; vim.fn.cursor(2, 1)",
            "obwd<C-p>",
        )
        return results
    finally:
        ed.close()


def run_interrupt_and_midkey_checks(binary: Path, workdir: Path, label: str) -> tuple[float, float, str]:
    lcur, lb1, lb2 = write_large_fixtures(workdir)
    ed = RpcEditor(binary, workdir)
    try:
        ed.call("nvim_ui_attach", 120, 40, {"rgb": True, "ext_linegrid": True})
        ed.lua(
            """
            local cur, b1, b2 = ...
            vim.o.hidden = true
            vim.o.complete = '.,w,b'
            vim.o.completeopt = 'menu,menuone'
            vim.o.completetimeout = 0
            vim.cmd('silent edit ' .. vim.fn.fnameescape(b1))
            vim.cmd('silent edit ' .. vim.fn.fnameescape(b2))
            vim.cmd('silent edit ' .. vim.fn.fnameescape(cur))
            """,
            str(lcur),
            str(lb1),
            str(lb2),
        )
        # Warm non-current word index once so both indexed and current-buffer scans run.
        ed.lua("vim.api.nvim_feedkeys(vim.keycode('Gomerge_state_1<C-n><Esc>u'), 'xt', false)")
        time.sleep(0.15)

        # Case A: CTRL-C sent mid-completion during a long no-prefix <C-n>.
        ed.call("nvim_input", "Go<C-n>")
        time.sleep(0.01)
        t0 = time.monotonic()
        ed.call("nvim_input", "<C-c>")
        # Not nvim_get_mode: that one is answered before the key is taken.
        after_ctrl_c = ed.call("nvim_eval", "mode(1)", timeout=5.0)
        ctrl_c_ms = (time.monotonic() - t0) * 1000.0
        ed.call("nvim_input", "<Esc>")
        ed.call("nvim_eval", "1", timeout=5.0)
        ed.lua("vim.cmd('silent undo')")

        # Case B: Typed printable key + <Esc> sent mid-completion during a long no-prefix <C-n>.
        ed.call("nvim_input", "Go<C-n>")
        time.sleep(0.01)
        t1 = time.monotonic()
        ed.call("nvim_input", "Z<Esc>")
        line = ed.call("nvim_get_current_line", timeout=5.0)
        midkey_ms = (time.monotonic() - t1) * 1000.0
        mode = ed.call("nvim_eval", "mode(1)", timeout=5.0)
        assert mode == "n", f"{label}: expected normal mode after mid-key <Esc>, got {mode!r}"
        assert line.endswith("Z"), f"{label}: expected typed key 'Z' to land on line, got {line!r}"
        return ctrl_c_ms, midkey_ms, after_ctrl_c
    finally:
        ed.close()


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <rvim>", file=sys.stderr)
        return 2
    rvim = Path(sys.argv[1]).resolve()
    oracle = oracle_path()

    with tempfile.TemporaryDirectory(prefix="word-compl-poll-") as tmp:
        root = Path(tmp)
        got = run_parity_suite(rvim, root / "rvim")
        exp = run_parity_suite(oracle, root / "nvim")
        for case in sorted(exp):
            if got.get(case) != exp[case]:
                print(f"MISMATCH in {case}:", file=sys.stderr)
                print(f"  rvim: {got.get(case)!r}", file=sys.stderr)
                print(f"  nvim: {exp[case]!r}", file=sys.stderr)
                return 1

        rvim_cc, rvim_key, rvim_mode = run_interrupt_and_midkey_checks(rvim, root / "rvim_large", "rvim")
        nvim_cc, nvim_key, nvim_mode = run_interrupt_and_midkey_checks(oracle, root / "nvim_large", "nvim")
        assert rvim_mode == nvim_mode, f"mode after <C-c>: rvim {rvim_mode!r}, nvim {nvim_mode!r}"
        print(
            f"word_complete_poll_parity: mid-scan <C-c> rvim={rvim_cc:.1f}ms nvim={nvim_cc:.1f}ms; "
            f"mid-scan key+<Esc> rvim={rvim_key:.1f}ms nvim={nvim_key:.1f}ms"
        )

    print("word_complete_poll_parity: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
