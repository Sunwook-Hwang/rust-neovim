-- 외부에서 파일이 바뀔 때 지금의 "전체 다시 읽기"가 무엇을 잃는지 보여준다.
-- 실행: export DIR=$(mktemp -d); XDG_STATE_HOME=$DIR XDG_DATA_HOME=$DIR rvim --headless -i NONE -u tests/live_files_repro.lua
-- (`--clean`에서는 T1.2 뒤에도 nvim과 같게 동작하므로 쓰지 않는다.)
-- T1.2가 끝나면 모든 줄이 ok여야 한다. 2026-12-28에는 nvim 0.12.6과 rvim이 똑같이 1~3에서 실패한다.
local dir = vim.env.DIR
local fcs = 0
vim.o.autoread = true
vim.api.nvim_create_autocmd("FileChangedShell", {
	callback = function()
		fcs = fcs + 1
	end,
})

local function numbered(n)
	local lines = {}
	for i = 1, n do
		lines[i] = "line " .. i
	end
	return lines
end
local function write(path, lines)
	local f = assert(io.open(path, "wb"))
	f:write(table.concat(lines, "\n") .. "\n")
	f:close()
end
local function open(name, n)
	local path = dir .. "/" .. name
	write(path, numbered(n))
	vim.cmd.edit(path)
	return path
end
local function check(what, got, want)
	io.stdout:write(("%s  %s: %s (기대 %s)\n"):format(got == want and "ok  " or "FAIL", what, got, want))
end

-- 1. 커서 위에 5줄이 끼어든다.
local path = open("insert.txt", 100)
vim.cmd("60,70fold | normal! zR")
vim.api.nvim_win_set_cursor(0, { 50, 0 })
vim.cmd("normal! mz")
local ns = vim.api.nvim_create_namespace("repro")
local mark = vim.api.nvim_buf_set_extmark(0, ns, 49, 0, {})
local lines = numbered(100)
for i = 1, 5 do
	table.insert(lines, 10, "new " .. i)
end
write(path, lines)
vim.cmd("checktime")
local function text(row)
	return vim.fn.getline(row)
end
check("커서가 있는 줄", text("."), "line 50")
check("마크가 있는 줄", text("'z"), "line 50")
check("extmark가 있는 줄", text(vim.api.nvim_buf_get_extmark_by_id(0, ns, mark, {})[1] + 1), "line 50")
check("접기의 첫 줄", text(vim.fn.foldlevel(60) == 1 and 60 or 65), "line 60")

-- 2. 10,000줄이 넘는 파일의 undo 이력.
path = open("undo.txt", 12000)
vim.api.nvim_buf_set_lines(0, 0, 1, false, { "my edit" })
vim.cmd("silent write")
lines = numbered(12000)
lines[1], lines[5] = "my edit", "agent edit"
write(path, lines)
vim.cmd("checktime")
check("내 편집의 undo 이력이 남음", #vim.fn.undotree().entries > 0, true)

-- 3. 쓰는 도중에 읽는다.
path = open("partial.txt", 1000)
write(path, numbered(300))
vim.cmd("checktime")
check("쓰는 도중의 줄 수", vim.api.nvim_buf_line_count(0), 1000)

-- 4. 저장하지 않은 편집이 있는데 디스크가 바뀐다. headless에는 대답할 사람이 없어 이벤트로 센다.
path = open("conflict.txt", 50)
vim.api.nvim_buf_set_lines(0, 0, 1, false, { "my edit" })
lines = numbered(50)
lines[40] = "agent edit"
write(path, lines)
fcs = 0
vim.cmd("silent! checktime")
check("내 편집이 남음", text(1), "my edit")
check("디스크가 바뀐 것을 알림", fcs > 0, true)
vim.cmd("qa!")
