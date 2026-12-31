local ffi=require('ffi')
ffi.cdef[[
typedef struct {
 int handle;uint32_t *chars;int32_t *attrs,*vcols;size_t *line_offset;int *dirty_col;
 int rows,cols;bool valid,throttled,blending,mouse_enabled;int zindex,comp_row,comp_col,comp_width,comp_height;
 size_t comp_index;bool comp_disabled,pending_comp_index_update;
} TestGrid;
typedef struct {TestGrid *target;int row_offset,col_offset;} TestView;
void grid_alloc(TestGrid *,int,int,bool,bool);void grid_free(TestGrid *);
void grid_clear_line(TestGrid *,size_t,int,bool);void grid_invalidate(TestGrid *);
uint32_t grid_getchar(TestGrid *,int,int,int *);
void grid_ins_lines(TestGrid *,int,int,int,int,int);void grid_del_lines(TestGrid *,int,int,int,int,int);
void screengrid_line_start(TestGrid *,int,int);void grid_line_put_schar(int,uint32_t,int);
int grid_line_puts(int,const char *,int,int);int grid_line_fill(int,int,uint32_t,int);
void grid_line_clear_end(int,int,int,int);void grid_line_mirror(int);void grid_line_flush(void);
void grid_put_linebuf(TestGrid *,int,int,int,int,int,int,int,int,int);
uint32_t schar_from_buf(const char *,size_t);uint32_t schar_from_char(int);uint32_t schar_from_str(const char *);
size_t schar_get(char *,uint32_t);size_t schar_len(uint32_t);int schar_cells(uint32_t);int schar_get_first_codepoint(uint32_t);
void line_do_arabic_shape(uint32_t *,int);
]]
local C=ffi.C;local rows={}
local function run(name,n,f)
 for i=1,1000 do f(i) end
 local sum=0;local start=vim.uv.hrtime();for i=1,n do sum=sum+f(i) end
 rows[#rows+1]={case=name,iterations=n,checksum=sum,ns=(vim.uv.hrtime()-start)/n}
end
local g=ffi.new('TestGrid[1]');g[0].throttled=true;C.grid_alloc(g,8,512,false,true)
run('clear-line-512',50000,function()C.grid_clear_line(g,0,512,true);return tonumber(g[0].chars[511])end)
run('allocate-copy-160x40',1000,function(i)C.grid_alloc(g,40,160,true,true);return tonumber(g[0].cols)end)
run('scroll-full-width-160',10000,function()C.grid_ins_lines(g,0,1,40,0,160);C.grid_del_lines(g,0,1,40,0,160);return tonumber(g[0].cols)end)
run('scroll-partial-width-80',10000,function()C.grid_ins_lines(g,0,1,40,0,80);C.grid_del_lines(g,0,1,40,0,80);return tonumber(g[0].cols)end)
run('line-fill-160',30000,function()C.screengrid_line_start(g,0,0);local n=C.grid_line_fill(0,160,32,0);C.grid_line_flush();return n end)
run('line-puts-unicode',20000,function()C.screengrid_line_start(g,0,0);local n=C.grid_line_puts(0,'界é 👩‍💻abc',-1,0);C.grid_line_flush();return n end)
local glyph=C.schar_from_str('👩‍💻')
run('glyph-first-codepoint',200000,function()return C.schar_get_first_codepoint(glyph)end)
run('glyph-cells',200000,function()return C.schar_cells(glyph)end)
C.grid_free(g);io.stdout:write(vim.json.encode(rows));io.stdout:write('\n')
