--- @brief Restore points: the files of a project as they were at a moment, and the way back. Nothing in the Git
--- repository of the project is changed for that, and Git is not asked to commit anything.
---
--- Everything runs in a thread. A callback gets an error, or nil and the result.

local api = vim.api
local work = require('vim.rvim._work')
local M = {}

--- @class vim.rvim.restore.Point
--- @field id integer
--- @field time integer Seconds since 1970.
--- @field label? string
--- @field undoes? integer The point to which the project was brought back right after this one was recorded.
--- @field head? string The commit that was checked out.
--- @field left_out vim.rvim.restore.LeftOut[] What was not recorded.

--- @class vim.rvim.restore.LeftOut
--- @field file string From the root of the project on.
--- @field reason string

--- @class vim.rvim.restore.Done
--- @field root string
--- @field undo integer The point with the files as they were before.
--- @field written string[] From the root of the project on, as in the other lists.
--- @field removed string[]
--- @field skipped vim.rvim.restore.LeftOut[]

--- @class vim.rvim.restore.Opts
--- @field buf? integer A buffer of the project.
--- @field path? string A file or folder of the project. Default: the current buffer, else the working directory.

--- @param opts vim.rvim.restore.Opts?
--- @param more table<string,any>
--- @return table<string,any>
local function args_of(opts, more)
  return vim.tbl_extend('error', work.project(opts), more)
end

--- The files of the loaded buffers, or only of those with changes that are not saved.
--- @param is_unsaved boolean?
--- @return string[]
local function open_files(is_unsaved)
  local files = {} --- @type string[]
  for _, buf in ipairs(api.nvim_list_bufs()) do
    local file = api.nvim_buf_is_loaded(buf) and work.file_of(buf)
    if file and (not is_unsaved or vim.bo[buf].modified) then
      files[#files + 1] = file
    end
  end
  return files
end

--- Records the project as it is on the disk. Without Git these are the files of the loaded buffers.
--- @param opts (vim.rvim.restore.Opts | {label?: string})?
--- @param callback fun(err: string?, point: vim.rvim.restore.Point?)
function M.record(opts, callback)
  local args = args_of(opts, { files = open_files(), label = opts and opts.label })
  work.start('restore.record', args, callback)
end

--- The points of the project, the newest first.
--- @param opts vim.rvim.restore.Opts?
--- @param callback fun(err: string?, result: {root: string, points: vim.rvim.restore.Point[]}?)
function M.list(opts, callback)
  work.start('restore.list', args_of(opts, {}), callback)
end

--- The files that are not as they were at the point.
--- @param id integer
--- @param opts vim.rvim.restore.Opts?
--- @param callback fun(err: string?, result: {root: string, changes: {file: string, status: 'added'|'modified'|'deleted'}[], left_out: vim.rvim.restore.LeftOut[]}?)
function M.changes(id, opts, callback)
  work.start('restore.changes', args_of(opts, { id = id }), callback)
end

--- The content of a file at the point, or the target if it was a link. Without `content` there was no such file.
--- @param id integer
--- @param file string From the root of the project on, or absolute.
--- @param opts vim.rvim.restore.Opts?
--- @param callback fun(err: string?, result: {content?: string, link?: boolean}?)
function M.read(id, file, opts, callback)
  work.start('restore.read', args_of(opts, { id = id, file = file }), callback)
end

--- Brings the files back to the point, and records before how they are, so that restoring that point undoes this. A
--- file with changes in a buffer that are not saved is skipped.
--- @param id integer
--- @param opts (vim.rvim.restore.Opts | {files?: string[]})? `files`: only these.
--- @param callback fun(err: string?, done: vim.rvim.restore.Done?)
function M.restore(id, opts, callback)
  local args = args_of(opts, {
    id = id,
    files = opts and opts.files,
    open = open_files(),
    unsaved = open_files(true),
  })
  work.start('restore.restore', args, function(err, done)
    for _, buf in ipairs(api.nvim_list_bufs()) do
      if api.nvim_buf_is_loaded(buf) and work.file_of(buf) then
        vim.cmd.checktime(buf)
      end
    end
    callback(err, done)
  end)
end

return M
