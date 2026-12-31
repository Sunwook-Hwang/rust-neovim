#!/usr/bin/env python3
"""RS-162: `hl_inspect` is built only when an attached UI has ext_hlstate.

1. Parity: with an `ext_hlstate` UI, the `hl_attr_define` info arrays (kind / ui_name / hi_name)
   match nvim for the same session (attach, syntax groups, a new combined attr).
2. Counter: with a plain `rgb` UI (no ext_hlstate, as the TUI attaches), rvi builds 0 inspect
   arrays (`RVI_HL_INSPECT_STATS_PATH`); with ext_hlstate it builds them as before.
"""

import json, os, subprocess, sys, tempfile, threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _mode_harness import lua_env  # noqa: E402
from terminal_ui_flush_parity import StreamUnpacker, mp_pack  # noqa: E402
from _editor_env import editor_env, oracle_path

ROOT = Path(__file__).resolve().parents[1]


SETUP = [
    "set termguicolors",
    "highlight RsOne guifg=#ff0000 gui=bold",
    "highlight RsTwo guibg=#00ff00 gui=italic",
    "highlight link RsLink RsOne",
    "call setline(1, ['alpha beta', 'gamma delta'])",
    "call matchadd('RsOne', 'alpha')",
    "call matchadd('RsLink', 'delta')",
    "set cursorline number",
    "redraw!",
]


def session(bin_path, hlstate, env):
    p = subprocess.Popen([bin_path, "--embed", "--clean", "-n"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.DEVNULL, env=env)
    defines, replies, done = [], {}, threading.Event()

    def reader():
        up = StreamUnpacker(p.stdout)
        try:
            while True:
                m = up.unpack()
                if m[0] == 1:
                    replies[m[1]] = m
                    done.set()
                elif m[0] == 2 and m[1] == "redraw":
                    for ev in m[2]:
                        if ev[0] == "hl_attr_define":
                            defines.extend(ev[1:])
        except EOFError:
            pass

    threading.Thread(target=reader, daemon=True).start()
    msgid = [0]

    def req(method, *args):
        msgid[0] += 1
        done.clear()
        p.stdin.write(mp_pack([0, msgid[0], method, list(args)]))
        p.stdin.flush()
        while msgid[0] not in replies:
            if not done.wait(10):
                raise RuntimeError(f"{bin_path}: no reply to {method}")
            done.clear()
        err = replies[msgid[0]][2]
        if err:
            raise RuntimeError(f"{bin_path}: {method} -> {err}")
        return replies[msgid[0]][3]

    req("nvim_ui_attach", 80, 12, {"rgb": True, "ext_linegrid": True, "ext_hlstate": hlstate})
    for cmd in SETUP:
        req("nvim_command", cmd)
    req("nvim_eval", "1")
    p.stdin.write(mp_pack([2, "nvim_command", ["qa!"]]))
    p.stdin.flush()
    p.wait(10)
    return defines


def info_set(defines):
    out = set()
    for d in defines:
        info = d[3] if len(d) > 3 else []
        out.add(json.dumps(sorted(json.dumps({k: v for k, v in i.items() if k != "id"}, sort_keys=True)
                                  for i in info)))
    return out


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    nvim = os.environ.get("NVIM_ORACLE") or oracle_path()
    if nvim and os.path.realpath(nvim) == os.path.realpath(rvi):
        nvim = None
    with tempfile.TemporaryDirectory(prefix="rs162-") as tmp:
        stats = os.path.join(tmp, "stats.json")
        env = lua_env(editor_env(rvi, RVI_HL_INSPECT_STATS_PATH=stats))
        if not os.environ.get("VIMRUNTIME"):
            env["VIMRUNTIME"] = str(ROOT / "runtime")

        got = session(rvi, True, env)
        with open(stats) as f:
            with_hlstate = json.load(f)["inspect_calls"]
        assert with_hlstate > 0, "ext_hlstate UI got no inspect arrays"
        if nvim:
            want = session(nvim, True, lua_env())
            assert info_set(got) == info_set(want), (
                f"hl_attr_define info differs:\n rvi only: {sorted(info_set(got) - info_set(want))[:5]}\n"
                f" nvim only: {sorted(info_set(want) - info_set(got))[:5]}")
        print(f"hl_inspect_lazy_parity: ext_hlstate info matches{' nvim' if nvim else ''} ({len(got)} defines)")

        session(rvi, False, env)
        with open(stats) as f:
            plain = json.load(f)["inspect_calls"]
        assert plain == 0, f"plain rgb UI: inspect_calls={plain} (expected 0, nobody reads them)"
        print(f"hl_inspect_lazy_parity: inspect_calls plain=0 hlstate={with_hlstate}")


if __name__ == "__main__":
    main()
