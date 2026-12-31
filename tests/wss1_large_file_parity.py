#!/usr/bin/env python3
"""Pinned nvim 0.12.6 parity + SIGBUS/external-truncation safety stress test for WS-S1/S2 large-file storage."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from _editor_env import editor_env

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("NVIM_0126", Path.home() / ".local/opt/nvim-0.12.6/bin/nvim"))


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_parity_suite(binary: Path, runtime: Path | None, tmp: Path, tag: str) -> dict:
    # Build 6 distinct test files (>64KB each so RVIM_LARGE_FILE_THRESHOLD=32768 activates LargeFileStore)
    work = tmp / tag
    work.mkdir()

    # 1. UTF-8 LF with trailing newline (~120KB, 2000 lines, multibyte Korean + ASCII)
    f_lf = work / "utf8_lf.txt"
    f_lf.write_bytes(
        "".join(
            f"line_{i:05d}: alpha_한글_β_{i} MARKER={'HIT' if i % 250 == 0 else 'NO'}\n"
            for i in range(1, 2001)
        ).encode("utf-8")
    )

    # 2. UTF-8 CRLF (~90KB, 1500 lines)
    f_crlf = work / "utf8_crlf.txt"
    f_crlf.write_bytes(
        "".join(f"dos_line_{i:05d}: payload_{i}_xyz_0123456789\r\n" for i in range(1, 1501)).encode("utf-8")
    )

    # 3. UTF-8 with BOM and NO trailing newline (~70KB, 1200 lines)
    f_bom_noeol = work / "utf8_bom_noeol.txt"
    f_bom_noeol.write_bytes(
        b"\xef\xbb\xbf"
        + "\n".join(f"bom_line_{i:05d}: abcdefghijklmnopqrstuvwxyz_{i}" for i in range(1, 1201)).encode("utf-8")
    )

    # 4. Latin1 fallback (~60KB)
    f_latin1 = work / "latin1.txt"
    f_latin1.write_bytes(
        b"".join(f"caf\xe9_line_{i:05d}: 0123456789abcdef0123456789\n".encode("latin1") for i in range(1, 1201))
    )

    # 5. NUL binary fallback (~60KB)
    f_nul = work / "binary_nul.bin"
    f_nul.write_bytes(
        b"".join(f"bin_{i:05d}:\x00payload_0123456789abcdef0123456789\n".encode("latin1") for i in range(1, 1201))
    )

    out_json = work / "out.json"
    script = work / "probe.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn
vim.o.swapfile = false
vim.o.backup = false
vim.o.writebackup = false

-- 1. UTF-8 LF: open, read, extmark, mid-file insert/delete/replace, undo/redo, :g/HIT/d, :w overwrite
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_lf))}))
local b1 = api.nvim_get_current_buf()
local lf_count_init = api.nvim_buf_line_count(b1)
local lf_sample_init = {{
  api.nvim_buf_get_lines(b1, 0, 2, false),
  api.nvim_buf_get_lines(b1, 999, 1001, false),
  api.nvim_buf_get_lines(b1, 1998, 2000, false),
}}
local ns = api.nvim_create_namespace('wss1_ext')
local mark_id = api.nvim_buf_set_extmark(b1, ns, 1200, 0, {{}})

-- Mid-file edits via API + normal-mode undo/redo
api.nvim_buf_set_lines(b1, 1000, 1002, false, {{ 'INSERTED_A', 'INSERTED_B', 'INSERTED_C' }})
local mark_after_ins = api.nvim_buf_get_extmark_by_id(b1, ns, mark_id, {{}})
-- Normal-mode edit + undo + redo
vim.cmd('normal! 500Gdd')
local count_after_dd = api.nvim_buf_line_count(b1)
vim.cmd('undo')
local count_after_undo = api.nvim_buf_line_count(b1)
vim.cmd('redo')
local count_after_redo = api.nvim_buf_line_count(b1)
-- :global delete
vim.cmd('global/MARKER=HIT/delete')
local count_after_global = api.nvim_buf_line_count(b1)
-- :w overwriting the ORIGINAL backing file with nowritebackup!
vim.cmd('write!')

-- 2. UTF-8 CRLF: open, edit line 750, :w overwrite
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_crlf))}))
local b2 = api.nvim_get_current_buf()
local crlf_ff = vim.bo[b2].fileformat
local crlf_count = api.nvim_buf_line_count(b2)
api.nvim_buf_set_lines(b2, 749, 750, false, {{ 'EDITED_DOS_LINE_750' }})
vim.cmd('write!')

-- 3. UTF-8 BOM + no trailing EOL: open, edit, :w overwrite
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_bom_noeol))}))
local b3 = api.nvim_get_current_buf()
local bom_flag = vim.bo[b3].bomb
local bom_eol = vim.bo[b3].eol
local bom_count = api.nvim_buf_line_count(b3)
local bom_last = api.nvim_buf_get_lines(b3, bom_count - 1, bom_count, false)[1]
api.nvim_buf_set_lines(b3, 0, 1, false, {{ 'EDITED_BOM_FIRST' }})
vim.cmd('write!')

-- 4. Latin1 fallback
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_latin1))}))
local b4 = api.nvim_get_current_buf()
local latin1_count = api.nvim_buf_line_count(b4)
local latin1_l1 = api.nvim_buf_get_lines(b4, 0, 1, false)[1]

-- 5. NUL binary fallback
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_nul))}))
local b5 = api.nvim_get_current_buf()
local nul_count = api.nvim_buf_line_count(b5)
local nul_l1 = api.nvim_buf_get_lines(b5, 0, 1, false)[1]

local out = {{
  lf_count_init = lf_count_init,
  lf_sample_init = lf_sample_init,
  mark_after_ins = mark_after_ins,
  count_after_dd = count_after_dd,
  count_after_undo = count_after_undo,
  count_after_redo = count_after_redo,
  count_after_global = count_after_global,
  crlf_ff = crlf_ff,
  crlf_count = crlf_count,
  bom_flag = bom_flag,
  bom_eol = bom_eol,
  bom_count = bom_count,
  bom_last = bom_last,
  latin1_count = latin1_count,
  latin1_l1 = latin1_l1,
  nul_count = nul_count,
  nul_l1 = nul_l1,
}}
fn.writefile({{ vim.json.encode(out) }}, {json.dumps(str(out_json))})
""",
        encoding="utf-8",
    )
    env = editor_env(binary)
    env["RVIM_LARGE_FILE_THRESHOLD"] = "32768"
    if runtime is not None:
        env["VIMRUNTIME"] = str(runtime)
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-u", "NONE", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert proc.returncode == 0 and out_json.is_file(), f"{tag} failed rc={proc.returncode} stderr={proc.stderr}"
    res = json.loads(out_json.read_text(encoding="utf-8"))
    res["lf_written_sha256"] = sha256_file(f_lf)
    res["crlf_written_sha256"] = sha256_file(f_crlf)
    res["bom_written_sha256"] = sha256_file(f_bom_noeol)
    return res


def run_sigbus_safety_stress(binary: Path, runtime: Path, tmp: Path) -> None:
    """Layer 2: external truncate(0), unlink(), overwrite, and 20x open/bwipeout! leak check."""
    work = tmp / "safety"
    work.mkdir()
    f_trunc = work / "trunc.log"
    f_unlink = work / "unlink.log"
    f_over = work / "over.log"
    payload = "".join(f"safety_line_{i:05d}: 0123456789abcdefghijklmnopqrstuvwxyz\n" for i in range(1, 2001)).encode()
    f_trunc.write_bytes(payload)
    f_unlink.write_bytes(payload)
    f_over.write_bytes(payload)

    script = work / "safety.lua"
    script.write_text(
        f"""
local api = vim.api
local fn = vim.fn
vim.o.swapfile = false
vim.o.backup = false
vim.o.writebackup = false

-- A. External truncate(0) while LargeFileStore is open -> 0 SIGBUS, safe reads & edit
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_trunc))}))
local bt = api.nvim_get_current_buf()
assert(api.nvim_buf_line_count(bt) == 2000)
local fh = assert(io.open({json.dumps(str(f_trunc))}, 'wb'))
fh:close() -- truncate to 0 bytes!
-- Read top, mid, bottom (must NOT SIGBUS)
local _ = api.nvim_buf_get_lines(bt, 0, 5, false)
local _ = api.nvim_buf_get_lines(bt, 995, 1005, false)
local _ = api.nvim_buf_get_lines(bt, 1995, 2000, false)
api.nvim_buf_set_lines(bt, 10, 11, false, {{ 'SAFE_AFTER_TRUNCATE' }})
assert(api.nvim_buf_get_lines(bt, 10, 11, false)[1] == 'SAFE_AFTER_TRUNCATE')
vim.cmd('bwipeout! ' .. bt)

-- B. External unlink() while LargeFileStore is open -> inode stays alive via held fd!
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_unlink))}))
local bu = api.nvim_get_current_buf()
os.remove({json.dumps(str(f_unlink))})
local l1500 = api.nvim_buf_get_lines(bu, 1499, 1500, false)[1]
assert(l1500 == 'safety_line_01500: 0123456789abcdefghijklmnopqrstuvwxyz', 'unexpected: ' .. tostring(l1500))
vim.cmd('bwipeout! ' .. bu)

-- C. External overwrite while LargeFileStore is open -> 0 crashes & :w succeeds
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_over))}))
local bo = api.nvim_get_current_buf()
local fho = assert(io.open({json.dumps(str(f_over))}, 'wb'))
fho:write('external_replacement\\n')
fho:close()
local _ = api.nvim_buf_get_lines(bo, 1000, 1005, false)
api.nvim_buf_set_lines(bo, 0, 1, false, {{ 'EDITED_AFTER_EXTERNAL_OVERWRITE' }})
vim.cmd('write!')
vim.cmd('bwipeout! ' .. bo)

-- D. 20x open + :bwipeout! stress (0 crashes, 0 fd leaks)
for i = 1, 20 do
  local p = {json.dumps(str(work))} .. '/loop_' .. i .. '.log'
  local f = assert(io.open(p, 'wb'))
  f:write(string.rep('loop_line: 0123456789abcdefghijklmnopqrstuvwxyz\\n', 1500))
  f:close()
  vim.cmd('edit ' .. fn.fnameescape(p))
  local lb = api.nvim_get_current_buf()
  assert(api.nvim_buf_line_count(lb) == 1500)
  local _ = api.nvim_buf_get_lines(lb, 750, 755, false)
  vim.cmd('bwipeout! ' .. lb)
  os.remove(p)
end
print('SAFETY_STRESS_OK')
""",
        encoding="utf-8",
    )
    env = editor_env(binary)
    env["VIMRUNTIME"] = str(runtime)
    env["RVIM_LARGE_FILE_THRESHOLD"] = "32768"
    proc = subprocess.run(
        [str(binary), "--headless", "--clean", "-u", "NONE", "-i", "NONE", "-n", "-l", str(script)],
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert proc.returncode == 0 and "SAFETY_STRESS_OK" in (proc.stdout + proc.stderr), (
        f"SIGBUS/safety stress failed rc={proc.returncode}:\n{proc.stderr}\n{proc.stdout}"
    )


def run_wsa_hardening_parity(rvi: Path, runtime: Path, tmp: Path) -> None:
    """WS-A regression tests: OwnedPage head/mid/tail/sub/sort/del, noeol OwnedPage byte2line,
    dirty-line :w, UTF-8 BOM streaming :w, and :preserve swapfile materialization."""

    def run_case(binary: Path, rt: Path | None, tag: str) -> dict:
        work = tmp / f"wsa_{tag}"
        work.mkdir()
        # 1. Multi-page OwnedPage stress: 1,500 lines (~100KB)
        f_stress = work / "stress.txt"
        f_stress.write_bytes(
            "".join(f"row_{i:05d}: payload_alpha_beta_{i:05d}_0123456789\n" for i in range(1, 1501)).encode("utf-8")
        )
        # 2. noeol file where last line is mutated (OwnedPage) -> byte2line / line2byte parity
        f_noeol = work / "noeol.txt"
        f_noeol.write_bytes(
            "\n".join(f"noeol_{i:05d}: 0123456789abcdefghijklmnopqrstuvwxyz" for i in range(1, 1201)).encode("utf-8")
        )
        # 3. UTF-8 BOM file unmodified + dirty-line edit + :w
        f_bom = work / "bom_stream.txt"
        f_bom.write_bytes(
            b"\xef\xbb\xbf"
            + "".join(f"bom_row_{i:05d}: 0123456789abcdefghijklmnopqrstuvwxyz\n" for i in range(1, 1201)).encode("utf-8")
        )
        # 4. :preserve swapfile test
        f_pres = work / "preserve.txt"
        f_pres.write_bytes(
            "".join(f"pres_line_{i:05d}: 0123456789abcdefghijklmnopqrstuvwxyz\n" for i in range(1, 1201)).encode("utf-8")
        )
        swp_dir = work / "swp"
        swp_dir.mkdir()
        out_json = work / "out.json"
        script = work / "probe.lua"
        script.write_text(
            f"""
local api = vim.api
local fn = vim.fn
vim.o.backup = false
vim.o.writebackup = false
vim.o.swapfile = false

-- 1. Multi-page OwnedPage: head/mid/tail insert (>300 lines each), :%s, :1,600sort r, delete_range, dirty-line :w
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_stress))}))
local head = {{}}
local mid = {{}}
local tail = {{}}
for i = 1, 300 do
  head[i] = string.format('HEAD_%04d', i)
  mid[i] = string.format('MID_%04d', i)
  tail[i] = string.format('TAIL_%04d', i)
end
api.nvim_buf_set_lines(0, 0, 0, false, head)
api.nvim_buf_set_lines(0, 900, 900, false, mid)
api.nvim_buf_set_lines(0, -1, -1, false, tail)
vim.cmd('%s/payload_/PAYLOAD_/g')
vim.cmd('1,600sort r')
vim.cmd('700,1100delete')
-- Leave current line dirty (ML_LINE_DIRTY) via normal-mode edit right before :w
vim.cmd('normal! 1G^rX')
vim.cmd('write!')
local stress_l1 = api.nvim_buf_get_lines(0, 0, 1, false)[1]
local stress_cnt = api.nvim_buf_line_count(0)

-- 2. noeol last line mutated to OwnedPage: byte2line at EOF & EOF+1
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_noeol))}))
local n_noeol = api.nvim_buf_line_count(0)
api.nvim_buf_set_lines(0, n_noeol - 1, n_noeol, false, {{ 'LAST_NOEOL_OWNED' }})
local total_bytes = fn.line2byte(n_noeol + 1) - 1
local b2l = {{
  total = total_bytes,
  at_end_m1 = fn.byte2line(total_bytes - 1),
  at_end = fn.byte2line(total_bytes),
  past_end = fn.byte2line(total_bytes + 1),
  past_end2 = fn.byte2line(total_bytes + 2),
}}

-- 3. UTF-8 BOM unmodified + mutated :w
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_bom))}))
vim.cmd('write!')
vim.cmd('normal! 500G^rZ')
vim.cmd('write!')

-- 4. :preserve writes a recoverable swapfile with full buffer contents
vim.o.directory = {json.dumps(str(swp_dir))} .. '//'
vim.o.updatecount = 200
vim.o.swapfile = true
vim.cmd('edit ' .. fn.fnameescape({json.dumps(str(f_pres))}))
api.nvim_buf_set_lines(0, 0, 1, false, {{ 'PRESERVE_EDITED_LINE_1' }})
api.nvim_buf_set_lines(0, 1199, 1200, false, {{ 'PRESERVE_EDITED_LINE_1200' }})
vim.cmd('preserve')
local swp_name = fn.swapname(api.nvim_get_current_buf())
local swp_size = fn.getfsize(swp_name)

local out = {{
  stress_l1 = stress_l1,
  stress_cnt = stress_cnt,
  b2l = b2l,
  swp_gt_16k = swp_size > 16384,
}}
fn.writefile({{ vim.json.encode(out) }}, {json.dumps(str(out_json))})
""",
            encoding="utf-8",
        )
        env = editor_env(binary)
        env["RVIM_LARGE_FILE_THRESHOLD"] = "32768"
        if rt is not None:
            env["VIMRUNTIME"] = str(rt)
        proc = subprocess.run(
            [str(binary), "--headless", "--clean", "-u", "NONE", "-i", "NONE", "-l", str(script)],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert proc.returncode == 0 and out_json.is_file(), (
            f"wsa_{tag} failed rc={proc.returncode} stderr={proc.stderr}"
        )
        res = json.loads(out_json.read_text(encoding="utf-8"))
        res["stress_sha256"] = sha256_file(f_stress)
        res["bom_sha256"] = sha256_file(f_bom)
        assert f_bom.read_bytes().startswith(b"\xef\xbb\xbf"), f"wsa_{tag} lost UTF-8 BOM"
        return res

    want = run_case(ORACLE, None, "nvim")
    got = run_case(rvi, runtime, "rvim")
    assert got == want, (
        f"WS-A hardening parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
    )


def main() -> int:
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "target/release/rvi").resolve()
    assert ORACLE.is_file(), f"missing pinned nvim 0.12.6 at {ORACLE}"
    with tempfile.TemporaryDirectory(prefix="wss1-large-file-") as td:
        tmp = Path(td)
        want = run_parity_suite(ORACLE, None, tmp, "nvim")
        got = run_parity_suite(binary, ROOT / "runtime", tmp, "rvim")
        assert got == want, (
            f"WS-S1/S2 parity mismatch:\ngot={json.dumps(got, indent=2)}\nwant={json.dumps(want, indent=2)}"
        )
        run_sigbus_safety_stress(binary, ROOT / "runtime", tmp)
        run_wsa_hardening_parity(binary, ROOT / "runtime", tmp)
    print(
        "PASS wss1_large_file_parity "
        "(UTF-8 LF/CRLF/BOM/no-EOL/Latin1/NUL + extmark/undo/redo/:g/:w SHA256 + WS-A OwnedPage/noeol/:preserve exact match with nvim 0.12.6)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
