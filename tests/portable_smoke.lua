local a = vim.api
assert(vim.fn.has("nvim") == 1)
print("Executable path: " .. vim.v.progpath)
assert(vim.v.progpath:match("/usr/bin/nvim$"), vim.v.progpath)
assert(vim.v.progname ~= "", vim.v.progname)
assert(vim.env.ARGV0 == nil, "leaked ARGV0: " .. tostring(vim.env.ARGV0))
local pkg_lib = vim.v.progpath:gsub("/usr/bin/nvim$", "/usr/lib")
assert(
  vim.env.LD_LIBRARY_PATH == nil or not vim.env.LD_LIBRARY_PATH:find(pkg_lib, 1, true),
  "leaked package LD_LIBRARY_PATH: " .. tostring(vim.env.LD_LIBRARY_PATH)
)
local pty_chunks = {}
local pty_job = vim.fn.jobstart(
  {
    "/bin/sh",
    "-c",
    [[printf 'ARGV0=<%s>\nLD_LIBRARY_PATH=<%s>\n' "${ARGV0-}" "${LD_LIBRARY_PATH-}"]],
  },
  {
    pty = true,
    on_stdout = function(_, data)
      if data then
        table.insert(pty_chunks, table.concat(data, "\n"))
      end
    end,
  }
)
assert(pty_job > 0, "failed to start pty env probe")
local pty_rc = vim.fn.jobwait({ pty_job }, 5000)[1]
assert(pty_rc == 0, "pty env probe exited with " .. tostring(pty_rc))
local pty_out = table.concat(pty_chunks, "\n"):gsub("\r", "")
assert(pty_out:find("ARGV0=<>", 1, true), "pty child saw non-empty ARGV0: " .. pty_out)
local pty_ld = pty_out:match("LD_LIBRARY_PATH=<([^>]*)>")
assert(pty_ld ~= nil, "missing LD_LIBRARY_PATH in pty output: " .. pty_out)
assert(not pty_ld:find(pkg_lib, 1, true), "pty child saw package LD_LIBRARY_PATH: " .. pty_ld)
local child = vim.fn.system({vim.v.progpath, "--clean", "--headless", "+lua print('portable-child-ok')", "+qa"})
assert(vim.v.shell_error == 0 and child:find("portable-child-ok", 1, true), child)
assert(require("lpeg").match(require("lpeg").P("release"), "release") == 8)
local b = a.nvim_get_current_buf()
a.nvim_buf_set_lines(b, 0, -1, false, {"한글 🙂", "release"})
vim.cmd("undo")
assert(a.nvim_buf_get_lines(b, 0, -1, false)[1] == "")
vim.cmd("redo")
assert(a.nvim_buf_get_lines(b, 0, -1, false)[1] == "한글 🙂")
local file = vim.fn.tempname()
vim.cmd("write " .. vim.fn.fnameescape(file))
assert(vim.deep_equal(vim.fn.readfile(file), {"한글 🙂", "release"}))
assert(vim.fn.delete(file) == 0)
vim.cmd("vsplit")
assert(#a.nvim_list_wins() == 2)
local runtime = vim.env.VIMRUNTIME
assert(runtime and runtime:match("/usr/share/nvim/runtime$"))
assert(vim.fn.filereadable(runtime .. "/doc/help.txt") == 1)
local parsers = a.nvim_get_runtime_file("parser/lua.*", true)
assert(#parsers == 1, vim.inspect(parsers))
assert(parsers[1]:match("/usr/lib/nvim/parser/lua%.so$"), parsers[1])
assert(vim.treesitter.get_string_parser("local x = 1", "lua"):parse()[1]:root():type() == "chunk")
assert(vim.treesitter.get_string_parser("int main(void) { return 0; }", "c"):parse()[1])
print("Portable release: Unicode, undo/redo, file write, split, LPeg, runtime and parsers OK")
