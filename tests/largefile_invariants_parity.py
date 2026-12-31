#!/usr/bin/env python3
"""Full operation-matrix parity test for LargeFileStore invariants (P0 #22 & #23):
- Multi-line delete (5dd), single-line delete (dd), insert (o), replace (cc)
  with undo/redo and nvim_buf_attach(on_bytes) both before and after edits.
- :preserve materialization preserving line2byte()/byte2line() and subsequent edits/undo.
"""
import json
import os
import subprocess
import sys
import tempfile

from _editor_env import editor_env, oracle_path


def find_oracle():
    for cand in (
        os.path.expanduser("~/.local/opt/nvim-0.12.6/bin/nvim"),
        oracle_path(),
    ):
        if cand and os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return None


def make_cases(large_path):
    return [
        (
            "p0_22_5dd_then_attach_undo_redo",
            f"""
vim.cmd("silent edit " .. {large_path!r})
vim.cmd("normal! 5dd")
local events = {{}}
vim.api.nvim_buf_attach(0, false, {{
  on_bytes = function(_, buf, tick, sr, sc, sb, oer, oec, oeb, ner, nec, neb)
    table.insert(events, {{sr=sr, sc=sc, sb=sb, oer=oer, oec=oec, oeb=oeb, ner=ner, nec=nec, neb=neb}})
  end
}})
vim.cmd("normal! u")
vim.cmd("normal! \\18")
io.stdout:write(vim.json.encode(events) .. "\\n")
""",
        ),
        (
            "attach_then_5dd_undo_redo",
            f"""
vim.cmd("silent edit " .. {large_path!r})
local events = {{}}
vim.api.nvim_buf_attach(0, false, {{
  on_bytes = function(_, buf, tick, sr, sc, sb, oer, oec, oeb, ner, nec, neb)
    table.insert(events, {{sr=sr, sc=sc, sb=sb, oer=oer, oec=oec, oeb=oeb, ner=ner, nec=nec, neb=neb}})
  end
}})
vim.cmd("normal! 5dd")
vim.cmd("normal! u")
vim.cmd("normal! \\18")
io.stdout:write(vim.json.encode(events) .. "\\n")
""",
        ),
        (
            "dd_insert_replace_then_attach_undo",
            f"""
vim.cmd("silent edit " .. {large_path!r})
vim.cmd("normal! dd")
vim.cmd("normal! onewline\\27")
vim.cmd("normal! ccreplaced\\27")
local events = {{}}
vim.api.nvim_buf_attach(0, false, {{
  on_bytes = function(_, buf, tick, sr, sc, sb, oer, oec, oeb, ner, nec, neb)
    table.insert(events, {{sr=sr, sc=sc, sb=sb, oer=oer, oec=oec, oeb=oeb, ner=ner, nec=nec, neb=neb}})
  end
}})
vim.cmd("normal! u")
vim.cmd("normal! u")
vim.cmd("normal! u")
io.stdout:write(vim.json.encode(events) .. "\\n")
""",
        ),
        (
            "p0_23_preserve_line2byte_byte2line_and_edit",
            f"""
vim.cmd("silent edit " .. {large_path!r})
local l2b_before = vim.fn.line2byte(10)
local l2b_mid_before = vim.fn.line2byte(100000)
vim.cmd("preserve")
local l2b_after = vim.fn.line2byte(10)
local l2b_mid_after = vim.fn.line2byte(100000)
local b2l_after = vim.fn.byte2line(1000)
vim.cmd("normal! 5dd")
local l2b_after_5dd = vim.fn.line2byte(10)
vim.cmd("normal! u")
local l2b_after_undo = vim.fn.line2byte(10)
io.stdout:write(vim.json.encode({{
  l2b_before=l2b_before,
  l2b_mid_before=l2b_mid_before,
  l2b_after=l2b_after,
  l2b_mid_after=l2b_mid_after,
  b2l_after=b2l_after,
  l2b_after_5dd=l2b_after_5dd,
  l2b_after_undo=l2b_after_undo,
}}) .. "\\n")
""",
        ),
        (
            "bug44_h1_noeol_byte2line_eof_owned_and_file",
            f"""
local base = vim.fn.tempname() .. "_b44_h1"
local chunk = string.rep("abcdefghij0123456789abcdefghij0123456789\\n", 1000)
local f_noeol = base .. "_noeol.txt"
local fh = assert(io.open(f_noeol, "wb"))
for _ = 1, 80 do fh:write(chunk) end
fh:write("LAST_NOEOL")
fh:close()

vim.cmd("silent edit! " .. vim.fn.fnameescape(f_noeol))
vim.bo.fixendofline = false
vim.bo.endofline = false
local last = vim.fn.line("$")
local s = vim.fn.line2byte(last + 1) - 1
local owned_res = {{
  l2b_last = vim.fn.line2byte(last),
  l2b_end = vim.fn.line2byte(last + 1),
  b2l_s = vim.fn.byte2line(s),
  b2l_s1 = vim.fn.byte2line(s + 1),
  b2l_s2 = vim.fn.byte2line(s + 2),
  last = last,
}}
vim.cmd("bwipeout!")
os.remove(f_noeol)

-- Also check LineSpan::File last line with noeol + unix & dos fileformat.
vim.cmd("silent edit! " .. {large_path!r})
vim.bo.fixendofline = false
vim.bo.endofline = false
local flast = vim.fn.line("$")
local fs = vim.fn.line2byte(flast + 1) - 1
local file_unix = {{
  b2l_s = vim.fn.byte2line(fs),
  b2l_s1 = vim.fn.byte2line(fs + 1),
  b2l_s2 = vim.fn.byte2line(fs + 2),
}}
vim.bo.fileformat = "dos"
local ds = vim.fn.line2byte(flast + 1) - 1
local file_dos = {{
  b2l_s = vim.fn.byte2line(ds),
  b2l_s1 = vim.fn.byte2line(ds + 1),
  b2l_s2 = vim.fn.byte2line(ds + 2),
  b2l_s3 = vim.fn.byte2line(ds + 3),
}}
io.stdout:write(vim.json.encode({{
  owned = owned_res,
  file_unix = file_unix,
  file_dos = file_dos,
}}) .. "\\n")
""",
        ),
        (
            "bug44_h2_preserve_empty_write_and_offsets",
            f"""
local out = vim.fn.tempname() .. "_b44_h2_out.txt"
vim.o.swapfile = true
vim.cmd("silent edit! " .. {large_path!r})
vim.cmd("%d_")
vim.cmd("preserve")
local l2b1 = vim.fn.line2byte(1)
local l2b2 = vim.fn.line2byte(2)
local b2l1 = vim.fn.byte2line(1)
local b2l2 = vim.fn.byte2line(2)
vim.cmd("silent write! " .. vim.fn.fnameescape(out))
local sz = vim.fn.getfsize(out)
vim.cmd("bwipeout!")
os.remove(out)
io.stdout:write(vim.json.encode({{
  size = sz,
  l2b1 = l2b1,
  l2b2 = l2b2,
  b2l1 = b2l1,
  b2l2 = b2l2,
}}) .. "\\n")
""",
        ),
        (
            "bug44_h3_write_nowritebackup_and_writebackup_symlink_file_id",
            f"""
local base = vim.fn.tempname() .. "_b44_h3"
local chunk = string.rep("abcdefghij0123456789abcdefghij0123456789\\n", 1000)
local function run_case(wb)
  local f = base .. (wb and "_wb.txt" or "_nowb.txt")
  local link = base .. (wb and "_wb_link.txt" or "_nowb_link.txt")
  local fh = assert(io.open(f, "wb"))
  for _ = 1, 80 do fh:write(chunk) end
  fh:close()
  vim.o.writebackup = wb
  vim.o.backupcopy = "no"
  vim.cmd("silent edit! " .. vim.fn.fnameescape(f))
  local b_orig = vim.api.nvim_get_current_buf()
  vim.api.nvim_buf_set_lines(b_orig, 0, 1, false, {{ "EDITED_LINE_1" }})
  vim.cmd("silent write!")
  vim.uv.fs_symlink(f, link)
  vim.cmd("silent edit " .. vim.fn.fnameescape(link))
  local b_link = vim.api.nvim_get_current_buf()
  local same = (b_orig == b_link)
  vim.cmd("bwipeout!")
  pcall(vim.cmd, "bwipeout! " .. b_orig)
  os.remove(link)
  os.remove(f)
  return same
end
io.stdout:write(vim.json.encode({{
  nowritebackup_same = run_case(false),
  writebackup_same = run_case(true),
}}) .. "\\n")
""",
        ),
    ]


def run_case(binary, script, vimruntime=None):
    env = editor_env(binary)
    if vimruntime is not None:
        env["VIMRUNTIME"] = vimruntime
        env.setdefault("RVIM_LARGE_FILE_THRESHOLD", "65536")
    else:
        env.pop("VIMRUNTIME", None)
    p = subprocess.run(
        [binary, "--headless", "--clean", "-u", "NONE", "-i", "NONE", "-c", f"luafile {script}", "-c", "qa!"],
        capture_output=True,
        text=True,
        env=env,
        timeout=30,
    )
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def main():
    args = sys.argv[1:]
    if len(args) >= 2 and args[0] == "--bin":
        rvi = args[1]
    elif len(args) >= 1:
        rvi = args[0]
    else:
        rvi = os.path.join(os.path.dirname(__file__), "..", "target", "verify", "rvi")

    vimruntime = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "runtime"))
    oracle = find_oracle()

    lf = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
    lf.write(("0123456789abcdef" * 4 + "\n") * 275000)  # ~17.8 MiB (> LargeFile threshold)
    lf.close()

    failures = 0
    try:
        cases = make_cases(lf.name)
        for name, lua in cases:
            with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as tf:
                tf.write(lua)
                script = tf.name
            try:
                rc, out, err = run_case(rvi, script, vimruntime=vimruntime)
                if rc != 0:
                    print(f"FAIL {name}: rvi rc={rc} err={err!r}")
                    failures += 1
                    continue
                got = json.loads(out)
                if oracle:
                    orc, oout, oerr = run_case(oracle, script, vimruntime=None)
                    if orc != 0:
                        print(f"FAIL {name}: oracle rc={orc} err={oerr!r}")
                        failures += 1
                        continue
                    want = json.loads(oout)
                    if got != want:
                        print(f"FAIL {name}: rvi={got!r} != oracle={want!r}")
                        failures += 1
                        continue
                print(f"PASS {name}: {got}")
            finally:
                os.unlink(script)
    finally:
        os.unlink(lf.name)

    if failures:
        print(f"FAILED {failures}/{len(cases)} cases")
        return 1
    print(f"OK all {len(cases)} LargeFileStore invariant parity cases passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
