-- Fixture for tests/probe_mismatch_report.py: every record differs between the two
-- editors (their executable paths differ), in each record shape the probes use.
local function hex(text) return (text:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local report = {
  {'labelled record', true, hex(vim.inspect({vim.v.progpath}))},
  {true, hex(vim.v.progpath)},
  {vim.v.progpath},
  vim.v.progpath,
  vim.v.progpath:find('/baseline/', 1, true) and 1 or 2,
  {'face', true, hex(vim.v.progpath)},
  {'same in both', true, hex('unchanged')},
}
if vim.v.progpath:find('/baseline/', 1, true) then report[#report + 1] = 'trailing row' end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
