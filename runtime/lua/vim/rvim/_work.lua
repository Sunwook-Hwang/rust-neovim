-- The operations of the Rust crate `reovim-review`, which `vim.rvim.comments` and
-- `vim.rvim.restore` call.
local M = {}
local native = vim.rvim.review

--- Does the work now. An error is raised.
--- @param op string
--- @param args table<string,any>
--- @return table
function M.call(op, args)
  local result = native.call(op, args)
  if type(result) == 'string' then
    error(result, 0)
  end
  return result
end

--- Does the work in a thread. `callback` gets an error or the result, when the editor waits for input.
--- @param op string
--- @param args table<string,any>
--- @param callback fun(err: string?, result: table?)
function M.start(op, args, callback)
  local id --- @type integer|string
  local async --- @type uv.uv_async_t
  async = assert(vim.uv.new_async(vim.schedule_wrap(function()
    async:close()
    local result = native.take(id)
    if type(result) == 'string' then
      callback(result)
    else
      callback(nil, result)
    end
  end)))
  id = native.start(op, args, async)
  if type(id) == 'string' then
    async:close()
    error(id, 0)
  end
end

--- What says which project is meant: the file of `opts.buf`, `opts.path`, the file of the current buffer, or the
--- working directory.
--- @param opts {buf?: integer, path?: string}?
--- @return {path: string, cwd: string}
function M.project(opts)
  local path = opts and opts.path or M.file_of(opts and opts.buf or 0) or vim.fn.getcwd()
  return { path = vim.fn.fnamemodify(path, ':p'), cwd = vim.fn.getcwd() }
end

--- The name of the file that a buffer shows; nil if it shows no file.
--- @param buf integer
--- @return string?
function M.file_of(buf)
  local name = vim.api.nvim_buf_get_name(buf)
  if name ~= '' and vim.bo[buf].buftype == '' and not name:match('^%a[%w+.-]+://') then
    return name
  end
end

return M
