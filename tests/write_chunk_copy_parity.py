#!/usr/bin/env python3
"""`:w` line copy (cporter #15): written bytes match nvim, and lines are copied in chunks.

1. Parity: every case writes the same bytes as official nvim (fileformat unix/dos/mac,
   NUL and CR inside lines, a line longer than the write buffer, noeol, binary,
   latin1 and utf-16 conversion, undofile hash on reload).
2. Counter: writing 3,000 lines does <= 2 copy operations per line
   (`RVI_WRITE_STATS_PATH`); a byte-at-a-time copy does one per byte.
"""

import json, os, subprocess, sys, tempfile

from _editor_env import editor_env, oracle_path

LINES = [f"line {i:05d} payload abcdefghijklmnopqrstuvwxyz" for i in range(3000)]

CASES = {
    "unix": "",
    "dos": "vim.bo.fileformat = 'dos'",
    "mac": "vim.bo.fileformat = 'mac'",
    "noeol": "vim.bo.eol = false vim.bo.fixeol = false",
    "binary_noeol": "vim.bo.binary = true vim.bo.eol = false",
    "latin1": "vim.bo.fileencoding = 'latin1'",
    "utf16le": "vim.bo.fileencoding = 'utf-16le' vim.bo.bomb = true",
    "dos_utf16": "vim.bo.fileformat = 'dos' vim.bo.fileencoding = 'utf-16'",
}


def special_lines():
    lines = list(LINES[:400])
    lines[10] = "nul\0inside\0line"
    lines[11] = "cr\rinside\rline"
    lines[12] = "café 한글 \U0001f680"
    lines[13] = "L" * 20000
    lines[14] = ""
    return lines


def run(bin_path, lua, env=None):
    # From a file: Linux takes no argument of more than 128 KB.
    with tempfile.NamedTemporaryFile("w", suffix=".lua") as script:
        script.write(lua)
        script.flush()
        cmd = [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--cmd", f"luafile {script.name}", "+qa!"]
        res = subprocess.run(cmd, capture_output=True, text=True, timeout=60, env=editor_env(bin_path, **(env or {})))
    if res.returncode != 0:
        raise RuntimeError(f"{bin_path} exited {res.returncode}\n{res.stdout}\n{res.stderr}")
    return res.stdout + res.stderr


def write_case(bin_path, path, setup, lines, extra=""):
    lua = (
        f"vim.cmd('enew') vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.json.decode({json.dumps(json.dumps(lines))})) "
        f"{setup} {extra} vim.cmd('silent write! ' .. vim.fn.fnameescape({json.dumps(path)}))"
    )
    run(bin_path, lua)
    with open(path, "rb") as f:
        return f.read()


def test_parity(rvi, nvim, tmp):
    lines = special_lines()
    for name, setup in CASES.items():
        got = write_case(rvi, os.path.join(tmp, f"rvi-{name}.txt"), setup, lines)
        if nvim:
            want = write_case(nvim, os.path.join(tmp, f"nvim-{name}.txt"), setup, lines)
            assert got == want, f"{name}: rvi wrote {len(got)} bytes, nvim {len(want)}; first diff at " + str(
                next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
            )
        assert len(got) > 20000, f"{name}: short write ({len(got)} bytes)"
    print(f"write_chunk_copy_parity: {len(CASES)} cases match{' nvim' if nvim else ' (no nvim: size only)'}")


def test_undofile(rvi, tmp):
    udir = os.path.join(tmp, "undo")
    os.makedirs(udir)
    path = os.path.join(tmp, "undo.txt")
    with open(path, "w") as f:
        f.write("\n".join(LINES[:500]) + "\n")
    opts = f"vim.o.undodir = {json.dumps(udir)} vim.o.undofile = true vim.cmd('edit ' .. vim.fn.fnameescape({json.dumps(path)}))"
    run(rvi, f"{opts} vim.api.nvim_buf_set_lines(0, 0, 1, false, {{'edited\\0nul'}}) vim.cmd('write')")
    out = run(rvi, f"{opts} vim.cmd('silent undo') io.write('L1:' .. vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] .. '\\n')")
    assert f"L1:{LINES[0]}" in out, f"undofile hash rejected the file rvi wrote: {out[-400:]}"
    print("write_chunk_copy_parity: undofile reload ok")


def test_copy_ops(rvi, tmp):
    stats = os.path.join(tmp, "stats.json")
    env = {"RVI_WRITE_STATS_PATH": stats}
    path = os.path.join(tmp, "count.txt")
    lua = (
        f"vim.api.nvim_buf_set_lines(0, 0, -1, false, vim.json.decode({json.dumps(json.dumps(LINES))})) "
        f"vim.cmd('silent write! ' .. vim.fn.fnameescape({json.dumps(path)}))"
    )
    run(rvi, lua, env)
    with open(stats) as f:
        ops = json.load(f)["copy_ops"]
    limit = 2 * len(LINES)
    assert ops <= limit, f"copy_ops={ops} for {len(LINES)} lines (expected <= {limit}: chunk copy, not per byte)"
    print(f"write_chunk_copy_parity: copy_ops={ops} for {len(LINES)} lines")


def main():
    rvi = sys.argv[1] if len(sys.argv) > 1 else "build/reovim/bin/nvim"
    nvim = os.environ.get("NVIM_ORACLE") or oracle_path()
    if nvim and os.path.realpath(nvim) == os.path.realpath(rvi):
        nvim = None
    with tempfile.TemporaryDirectory(prefix="rvi-write-chunk-") as tmp:
        test_parity(rvi, nvim, tmp)
        test_undofile(rvi, tmp)
        test_copy_ops(rvi, tmp)


if __name__ == "__main__":
    main()
