local ffi = require('ffi')
ffi.cdef[[
typedef struct { uint32_t data; int32_t attr; } UCell;
typedef struct { int row, col, width, height; UCell **cells; } UGrid;
void ugrid_init(UGrid *);
void ugrid_free(UGrid *);
void ugrid_resize(UGrid *, int width, int height);
void ugrid_clear(UGrid *);
void ugrid_clear_chunk(UGrid *, int row, int col, int endcol, int32_t attr);
void ugrid_goto(UGrid *, int row, int col);
void ugrid_scroll(UGrid *, int top, int bot, int left, int right, int count);
]]
local grid = ffi.new('UGrid')
local results = {}
local function record()
  local state = { grid.row, grid.col, grid.width, grid.height, grid.cells ~= nil }
  if grid.cells ~= nil then
    for row = 0, grid.height - 1 do
      assert(grid.cells[row] ~= nil)
      for col = 0, grid.width - 1 do
        local cell = grid.cells[row][col]
        state[#state + 1] = cell.data
        state[#state + 1] = cell.attr
      end
    end
  end
  results[#results + 1] = state
end

local glyphs = { 0, 0x4180, 0x80000001, 0xffffffff }
local function seed()
  for row = 0, grid.height - 1 do
    for col = 0, grid.width - 1 do
      local index = row * grid.width + col
      grid.cells[row][col].data = glyphs[1 + index % #glyphs]
      grid.cells[row][col].attr = index - 5
    end
  end
end

-- Initialization and destruction only change the pointer to the row table.
grid.row, grid.col, grid.width, grid.height = -2, 3, 4, 5
grid.cells = ffi.cast('UCell **', 1)
ffi.C.ugrid_init(grid)
record()
ffi.C.ugrid_free(grid)
record()
for _, dims in ipairs({ { 0, 0 }, { 3, 0 }, { 0, 3 }, { 5, 4 }, { 1, 1 }, { 4, 3 } }) do
  ffi.C.ugrid_resize(grid, dims[1], dims[2])
  record()
  ffi.C.ugrid_goto(grid, grid.height - 1, grid.width)
  record()
  for row = 0, grid.height - 1 do
    for left = 0, grid.width do
      for finish = left, grid.width do
        seed()
        ffi.C.ugrid_clear_chunk(grid, row, left, finish, -17)
        record()
      end
    end
  end
  for top = 0, grid.height - 1 do
    for bot = top, grid.height - 1 do
      for left = 0, grid.width - 1 do
        for right = left, grid.width - 1 do
          local height = bot - top + 1
          for count = -height, height do
            seed()
            local rows = {}
            for i = 0, grid.height - 1 do rows[i] = grid.cells[i] end
            ffi.C.ugrid_scroll(grid, top, bot, left, right, count)
            for i = 0, grid.height - 1 do assert(rows[i] == grid.cells[i]) end
            record()
          end
        end
      end
    end
  end
  seed()
  ffi.C.ugrid_clear(grid)
  record()
end
seed()
ffi.C.ugrid_resize(grid, grid.width, grid.height)
record()
ffi.C.ugrid_free(grid)
record()
ffi.C.ugrid_free(grid)
record()
ffi.C.ugrid_resize(grid, 1, 2)
record()
ffi.C.ugrid_free(grid)
record()
vim.fn.writefile({ vim.json.encode(results) }, assert(vim.env.REOVIM_REPORT))
