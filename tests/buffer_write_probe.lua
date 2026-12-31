-- Compare connected buffer lifecycle and file-writing behavior in isolated directories.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function bytes(path)
  local f = io.open(path, 'rb')
  if not f then return false end
  local s = f:read('*a'); f:close(); return hex(s)
end
local function record(label, fn)
  local ok, value = pcall(fn)
  assert(ok, label .. ': ' .. tostring(value))
  report[#report + 1] = {label, hex(vim.json.encode({ok, value}))}
end
local function fresh(path, lines)
  vim.cmd('enew!')
  vim.api.nvim_buf_set_name(0, path)
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.fileencoding = 'utf-8'; vim.bo.fileformat = 'unix'
  vim.bo.binary = false; vim.bo.bomb = false
  vim.bo.endofline = true; vim.bo.fixendofline = true
end
vim.o.backup = false; vim.o.writebackup = false; vim.o.swapfile = false
vim.o.shada = ''; vim.o.backupdir = '.'; vim.o.backupext = '.bak'
for _, encoding in ipairs({'utf-8', 'utf-16le', 'utf-16be', 'ucs-2le', 'ucs-4le', 'latin1'}) do
  for _, format in ipairs({'unix', 'dos', 'mac'}) do
    for _, bomb in ipairs({false, true}) do
      local label = encoding .. '-' .. format .. '-' .. tostring(bomb)
      record(label, function()
        fresh(label, {'é text', 'line\0embedded', string.rep('abc', 4000)})
        vim.bo.fileencoding = encoding; vim.bo.fileformat = format; vim.bo.bomb = bomb
        vim.cmd('write')
        return {bytes(label), vim.bo.modified, vim.bo.endofline}
      end)
    end
  end
end
for _, binary in ipairs({false, true}) do
  for _, eol in ipairs({false, true}) do
    for _, fix in ipairs({false, true}) do
      local label = 'eol-' .. tostring(binary) .. tostring(eol) .. tostring(fix)
      record(label, function()
        fresh(label, {'alpha', 'beta'})
        vim.bo.binary = binary; vim.bo.endofline = eol; vim.bo.fixendofline = fix
        vim.cmd('write'); return {bytes(label), vim.bo.modified}
      end)
    end
  end
end
for _, copy in ipairs({'yes', 'no', 'auto'}) do
  for _, link in ipairs({'normal', 'symlink', 'hardlink'}) do
    local label = 'backup-' .. copy .. '-' .. link
    record(label, function()
      local f = assert(io.open(label .. '.target', 'wb')); f:write('original\n'); f:close()
      if link == 'symlink' then assert(vim.uv.fs_symlink(label .. '.target', label))
      elseif link == 'hardlink' then assert(vim.uv.fs_link(label .. '.target', label))
      else assert(vim.uv.fs_copyfile(label .. '.target', label)) end
      vim.cmd('edit! ' .. label)
      vim.api.nvim_buf_set_lines(0, 0, -1, false, {'replacement'})
      vim.o.backup = true; vim.o.writebackup = true; vim.bo.backupcopy = copy
      vim.cmd('write')
      vim.o.backup = false; vim.o.writebackup = false
      return {bytes(label), bytes(label .. '.bak'), bytes(label .. '.target'), vim.uv.fs_lstat(label).type}
    end)
  end
end
for _, encoding in ipairs({'utf-8', 'utf-16le', 'utf-16be', 'ucs-2le', 'ucs-4be', 'latin1', 'iso-8859-2', 'invalid-encoding'}) do
  for _, force in ipairs({false, true}) do
    local label = 'convert-' .. encoding .. '-' .. tostring(force)
    record(label, function()
      fresh(label, {string.rep('한글🙂é', 1300), 'tail'})
      vim.bo.fileencoding = encoding
      local ok, err = pcall(vim.cmd, force and 'write!' or 'write')
      return {ok, ok and '' or tostring(err):gsub(vim.pesc(vim.fn.getcwd()), '<run>'), bytes(label), vim.bo.modified}
    end)
  end
end
record('pre-event-delete', function()
  fresh('pre-delete', {'before'})
  local b = vim.api.nvim_get_current_buf()
  vim.api.nvim_create_autocmd('BufWritePre', {buffer = b, once = true, callback = function()
    vim.api.nvim_buf_delete(b, {force = true})
  end})
  local ok, err = pcall(vim.cmd, 'write')
  return {ok, ok and '' or tostring(err), bytes('pre-delete'), vim.api.nvim_buf_is_valid(b)}
end)
record('persistent-undo', function()
  vim.fn.mkdir('undo'); vim.o.undodir = 'undo'; vim.bo.undofile = true
  fresh('undo-file', {'before'}); vim.bo.undofile = true; vim.cmd('write')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'after'}); vim.cmd('write')
  local undofile = vim.fn.undofile(vim.fn.fnamemodify('undo-file', ':p'))
  local exists = vim.fn.filereadable(undofile)
  vim.cmd('bwipeout! | edit undo-file | undo')
  return {exists, vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.bo.modified}
end)
record('modeline-option', function()
  vim.o.modeline = true; vim.o.modelines = 5
  local f = assert(io.open('modeline', 'wb')); f:write('vim: set ts=3 sw=2 et:\nbody\n'); f:close()
  vim.cmd('edit! modeline'); return {vim.bo.tabstop, vim.bo.shiftwidth, vim.bo.expandtab}
end)
record('append-range', function()
  fresh('append', {'one', 'two', 'three'}); vim.cmd('write')
  vim.cmd('2,3write >> append'); return {bytes('append'), vim.bo.modified}
end)
record('other-existing-destination', function()
  fresh('source', {'source'}); vim.cmd('write')
  local f = assert(io.open('destination', 'wb')); f:write('old\n'); f:close()
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'new'})
  vim.o.backup = true; vim.bo.backupcopy = 'yes'; vim.cmd('write! destination'); vim.o.backup = false
  return {bytes('source'), bytes('destination'), bytes('destination.bak'), vim.bo.modified}
end)
record('patchmode', function()
  fresh('patch', {'old'}); vim.cmd('write'); vim.o.patchmode = '.orig'
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'new'}); vim.cmd('write'); vim.o.patchmode = ''
  return {bytes('patch'), bytes('patch.orig')}
end)
record('pre-event-modification', function()
  fresh('pre-event', {'before'})
  vim.api.nvim_create_autocmd('BufWritePre', {buffer = 0, once = true, callback = function()
    vim.api.nvim_buf_set_lines(0, 0, -1, false, {'after', 'event'})
  end})
  vim.cmd('write'); return {bytes('pre-event'), vim.bo.modified}
end)
record('pre-event-rename', function()
  fresh('pre-rename', {'renamed'})
  vim.api.nvim_create_autocmd('BufWritePre', {buffer = 0, once = true, callback = function()
    vim.api.nvim_buf_set_name(0, 'post-rename')
  end})
  vim.cmd('write'); return {bytes('pre-rename'), bytes('post-rename'), vim.bo.modified}
end)
record('write-command-event', function()
  fresh('command-event', {'contents'})
  vim.api.nvim_create_autocmd('BufWriteCmd', {buffer = 0, once = true, callback = function() vim.bo.modified = false end})
  vim.cmd('write'); return {bytes('command-event'), vim.bo.modified}
end)
record('readonly-force', function()
  fresh('readonly', {'data'}); vim.cmd('write'); vim.bo.readonly = true
  vim.api.nvim_buf_set_lines(0, 0, -1, false, {'forced'})
  local ok = pcall(vim.cmd, 'write'); vim.cmd('write!'); return {ok, bytes('readonly'), vim.bo.modified}
end)
record('completion-fuzzy-and-lastused', function()
  vim.cmd('enew!'); vim.api.nvim_buf_set_name(0, 'fuzzy-current')
  local a = vim.fn.bufadd('fuzzy-alpha'); local b = vim.fn.bufadd('fuzzy-beta')
  vim.fn.bufload(a); vim.fn.bufload(b)
  vim.cmd('buffer ' .. a .. ' | buffer ' .. b)
  vim.o.wildoptions = 'fuzzy'
  -- A fuzzy pattern is also tried against the full path, so earlier buffers
  -- match whenever the run directory's name happens to contain "f", "z", "y"
  -- in order. Those come back with a directory; keep the matches by name.
  local fuzzy = vim.tbl_filter(function(name) return not name:find('/', 1, true) end,
    vim.fn.getcompletion('fzy', 'buffer'))
  vim.o.wildoptions = ''
  local ordinary = vim.fn.getcompletion('fuzzy-', 'buffer')
  vim.cmd('bwipeout! ' .. a .. ' ' .. b)
  return {fuzzy, ordinary}
end)
record('completion-lifecycle', function()
  vim.cmd('enew!'); local a = vim.fn.bufadd('completion-alpha'); local b = vim.fn.bufadd('completion-beta')
  vim.fn.bufload(a); vim.fn.bufload(b)
  local names = vim.fn.getcompletion('completion-', 'buffer')
  vim.cmd('buffer ' .. a); vim.cmd('bdelete ' .. b); vim.cmd('bwipeout! ' .. a)
  return {names, vim.fn.bufexists(a), vim.fn.bufexists(b), vim.fn.bufloaded(b)}
end)
local f = assert(io.open(assert(os.getenv('REOVIM_REPORT')), 'w'))
f:write(vim.json.encode(report)); f:close(); vim.cmd('qa!')
