-- Compare every effective terminfo capability after actual TUI startup.
local scenarios = {
  { 'ansi' },
  { 'ansi', COLORTERM = 'truecolor' },
  { 'unrecognized-256', COLORTERM = '24bit' },
  { 'xterm' },
  { 'xterm', XTERM_VERSION = 'XTerm(358)' },
  { 'xterm', TERM_PROGRAM = 'Apple_Terminal' },
  { 'xterm', TERM_PROGRAM = 'iTerm.app', TMUX = 'yes' },
  { 'xterm-kitty' },
  { 'xterm-ghostty' },
  { 'linux' },
  { 'linux', COLORTERM = '1' },
  { 'rxvt-unicode' },
  { 'screen' },
  { 'tmux-256color' },
  { 'st' },
  { 'konsole', KONSOLE_VERSION = '221170' },
  { 'vte', VTE_VERSION = '3800' },
  { 'vte', VTE_VERSION = '5102' },
  { 'vte', VTE_VERSION = '5400' },
  { 'hterm' },
  { 'iterm2' },
  { 'alacritty' },
  { 'foot' },
  { 'cygwin' },
  { 'putty' },
  { 'vt220' },
  { 'interix' },
  { 'dtterm' },
  { 'wezterm', TERM_PROGRAM = 'WezTerm', TERM_PROGRAM_VERSION = '20210203-095644' },
}
local results = {}
for _, spec in ipairs(scenarios) do
  local env = {
    TERM = spec[1],
    COLORTERM = '',
    TERM_PROGRAM = '',
    XTERM_VERSION = '',
    TMUX = '',
    VTE_VERSION = '',
    KONSOLE_VERSION = '',
    KONSOLE_PROFILE_NAME = '',
    KONSOLE_DBUS_SESSION = '',
    TERM_PROGRAM_VERSION = '',
  }
  for k, v in pairs(spec) do
    if type(k) == 'string' then
      env[k] = v
    end
  end
  local log, socket = vim.fn.tempname(), vim.fn.tempname()
  local partial = ''
  local job = vim.fn.jobstart(
    { vim.v.progpath, '-u', 'NONE', '-i', 'NONE', '-V3' .. log, '--listen', socket },
    {
      pty = true,
      width = 61,
      height = 13,
      env = env,
      on_stdout = function(id, lines)
        partial = partial .. table.concat(lines, '\n')
        while true do
          local _, last = partial:find('\027[c', 1, true)
          if not last then
            break
          end
          partial = partial:sub(last + 1)
          vim.api.nvim_chan_send(id, '\027[?1;2c')
        end
      end,
    }
  )
  assert(job > 0)
  local rpc
  assert(vim.wait(5000, function()
    local ok, ch = pcall(vim.fn.sockconnect, 'pipe', socket, { rpc = true })
    if ok and ch > 0 then
      rpc = ch
      return true
    end
  end))
  local report
  assert(
    vim.wait(5000, function()
      local f = io.open(log, 'rb')
      if not f then
        return false
      end
      report = f:read('*a'):match('%-%-%- Terminal info %-%-%- {{{\n(.-)}}}')
      f:close()
      return report ~= nil
    end),
    spec[1]
  )
  local opts = vim.rpcrequest(rpc, 'nvim_eval', '[&term, &t_Co, &termguicolors]')
  vim.rpcnotify(rpc, 'nvim_command', 'qa!')
  assert(vim.fn.jobwait({ job }, 5000)[1] == 0)
  vim.fn.delete(log)
  results[#results + 1] = { spec[1], opts, #report, vim.fn.sha256(report) }
end
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
