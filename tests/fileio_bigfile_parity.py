#!/usr/bin/env python3
"""Parity and edge-case tests for big-file readfile fast-path and undofile skip."""

import json, os, subprocess, sys, tempfile

from _editor_env import editor_env, oracle_path


def run_lua(bin_path: str, lua_expr: str) -> str:
    cmd = [bin_path, "--clean", "--headless", "-u", "NONE", "-i", "NONE", "-n", "--cmd", f"lua {lua_expr}", "+qa!"]
    res = subprocess.run(cmd, env=editor_env(bin_path), capture_output=True, text=True, timeout=30)
    if res.returncode != 0:
        raise RuntimeError(f"{bin_path} exited {res.returncode}\nstdout: {res.stdout}\nstderr: {res.stderr}")
    return res.stdout + res.stderr


def inspect_file(bin_path: str, file_path: str, open_cmd: str = "edit") -> dict:
    lua = (
        f"vim.cmd({json.dumps(open_cmd + ' ' + file_path)}) "
        "local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false) "
        "local l2b = vim.fn.line2byte(#lines) "
        "local out = { count = #lines, first = lines[1] or '', last = lines[#lines] or '', "
        "ff = vim.bo.fileformat, fenc = vim.bo.fileencoding, bomb = vim.bo.bomb, eol = vim.bo.eol, "
        "l2b_1 = vim.fn.line2byte(1), l2b_last = l2b, "
        "b2l_mid = vim.fn.byte2line(math.max(1, math.floor(l2b / 2))), "
        "all_hash = vim.fn.sha256(table.concat(lines, '\\n')) } "
        "io.write('JSON:' .. vim.json.encode(out) .. '\\n')"
    )
    for line in run_lua(bin_path, lua).splitlines():
        if line.startswith("JSON:"):
            return json.loads(line[5:])
    raise RuntimeError(f"No JSON output from {bin_path}")


def test_undofile_lifecycle(rvi_bin: str, tmp: str):
    udir = os.path.join(tmp, "undodir")
    os.makedirs(udir, exist_ok=True)
    fpath = os.path.join(tmp, "undo_target.lua")
    initial = [f"local v_{i} = {i} -- padding line for undo test" for i in range(600)]
    with open(fpath, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(initial) + "\n")

    run_lua(
        rvi_bin,
        f"vim.o.undodir = {json.dumps(udir)} vim.o.undofile = true "
        f"vim.cmd('edit ' .. {json.dumps(fpath)}) "
        "vim.api.nvim_buf_set_lines(0, 0, 1, false, {'-- edited line 1'}) vim.cmd('write')",
    )
    ufiles = [x for x in os.listdir(udir) if not x.startswith(".")]
    assert len(ufiles) == 1, f"Expected 1 undofile in {udir}, got {ufiles}"

    reopen = (
        f"vim.o.undodir = {json.dumps(udir)} vim.o.undofile = true "
        f"vim.cmd('edit ' .. {json.dumps(fpath)}) vim.cmd('silent undo') "
        "io.write('LINE1:' .. vim.api.nvim_buf_get_lines(0, 0, 1, false)[1] .. '\\n')"
    )
    assert f"LINE1:{initial[0]}" in run_lua(rvi_bin, reopen), "Undo did not restore line 1"
    with open(fpath, "w", encoding="utf-8", newline="\n") as f:
        f.write("-- externally modified\n" + "\n".join(initial[1:]) + "\n")
    assert "LINE1:-- externally modified" in run_lua(rvi_bin, reopen), "Stale undofile was not rejected"


def write_bytes(path: str, data: bytes) -> str:
    with open(path, "wb") as f:
        f.write(data)
    return path


def test_parity_cases(rvi_bin: str, nvim_bin: str | None, tmp: str):
    p_mac = write_bytes(os.path.join(tmp, "mac.txt"), b"".join(f"mac line {i:04d} padding text here\r".encode() for i in range(500)))
    cases = [
        ("unix_utf8", write_bytes(os.path.join(tmp, "unix.txt"), b"".join(f"line {i:04d} hello 한글 🚀\n".encode() for i in range(500))), "edit"),
        ("dos_utf8", write_bytes(os.path.join(tmp, "dos.txt"), b"".join(f"dos line {i:04d} padding text here\r\n".encode() for i in range(500))), "edit"),
        ("mac_utf8_default_ffs", p_mac, "edit"),
        ("mac_utf8_with_mac_ffs", p_mac, "set ffs=unix,dos,mac | edit"),
        ("mixed_dos_unix", write_bytes(os.path.join(tmp, "mixed.txt"), b"".join(f"dos {i:04d} pad\r\n".encode() for i in range(300)) + b"".join(f"unix {i:04d} pad\n".encode() for i in range(300))), "edit"),
        ("noeol", write_bytes(os.path.join(tmp, "noeol.txt"), b"\n".join(f"noeol line {i:04d} padding text".encode() for i in range(500))), "edit"),
        ("embedded_nul", write_bytes(os.path.join(tmp, "nul.txt"), b"".join(b"before\x00after\n" if i == 250 else f"normal line {i:04d} padding text\n".encode() for i in range(500))), "edit"),
        ("long_line1", write_bytes(os.path.join(tmp, "long1.txt"), b"A" * 10000 + b"\n" + b"".join(f"after {i:04d} pad\n".encode() for i in range(400))), "edit"),
        ("long_mid", write_bytes(os.path.join(tmp, "longm.txt"), b"".join(f"before {i:04d} pad\n".encode() for i in range(300)) + b"B" * 12000 + b"\n" + b"".join(f"after {i:04d} pad\n".encode() for i in range(300))), "edit"),
        ("utf8_bom", write_bytes(os.path.join(tmp, "bom.txt"), b"\xef\xbb\xbf" + b"".join(f"bom line {i:04d} padding text\n".encode() for i in range(500))), "edit"),
        ("utf16le_bom", write_bytes(os.path.join(tmp, "u16le.txt"), b"\xff\xfe" + "".join(f"utf16le line {i:04d} café\n" for i in range(400)).encode("utf-16-le")), "edit"),
        ("utf16be_bom", write_bytes(os.path.join(tmp, "u16be.txt"), b"\xfe\xff" + "".join(f"utf16be line {i:04d} café\n" for i in range(400)).encode("utf-16-be")), "edit"),
        ("latin1", write_bytes(os.path.join(tmp, "latin1.txt"), b"".join(f"latin1 line {i:04d} caf\xe9 \xf1 \xfc\n".encode("latin-1") for i in range(500))), "edit"),
        ("bad_utf8_forced", write_bytes(os.path.join(tmp, "bad.txt"), b"".join(b"bad \xff\xfe\x80 bytes\n" if i == 250 else f"valid line {i:04d} padding text\n".encode() for i in range(500))), "edit ++enc=utf-8"),
        ("empty", write_bytes(os.path.join(tmp, "empty.txt"), b""), "edit"),
        ("big60k_lua", write_bytes(os.path.join(tmp, "big60k.lua"), b"".join(f"local function fn_{i}(a, b) return a + b + {i} end -- bigfile test\n".encode() for i in range(60000))), "edit"),
    ]
    for name, path, cmd in cases:
        got = inspect_file(rvi_bin, path, cmd)
        if nvim_bin:
            exp = inspect_file(nvim_bin, path, cmd)
            assert got == exp, f"Mismatch on {name!r}:\n  rvi:  {got}\n  nvim: {exp}"
        print(f"  PASS {name} (lines={got['count']}, ff={got['ff']}, fenc={got['fenc']})")


def main():
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <rvi-binary> [nvim-binary]", file=sys.stderr)
        sys.exit(2)
    rvi_bin = sys.argv[1]
    nvim_bin = sys.argv[2] if len(sys.argv) >= 3 else oracle_path()
    with tempfile.TemporaryDirectory(prefix="rvi-bigfile-parity-") as tmp:
        test_undofile_lifecycle(rvi_bin, tmp)
        print("  PASS undofile_lifecycle")
        test_parity_cases(rvi_bin, nvim_bin, tmp)
    print("ALL BIGFILE PARITY TESTS PASSED")


if __name__ == "__main__":
    main()
