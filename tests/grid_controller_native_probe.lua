local ffi=require('ffi')
ffi.cdef[[
typedef struct {
 int handle;uint32_t *chars;int32_t *attrs,*vcols;size_t *line_offset;int *dirty_col;
 int rows,cols;bool valid,throttled,blending,mouse_enabled;int zindex,comp_row,comp_col,comp_width,comp_height;
 size_t comp_index;bool comp_disabled,pending_comp_index_update;
} TestGrid;
typedef struct {TestGrid *target;int row_offset,col_offset;} TestView;
extern int Rows,Columns,RedrawingDisabled;void check_screensize(void);bool redrawing(void);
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
local C=ffi.C;local records={};local out=ffi.new('char[32]')
local function glyph(sc)
 local n=tonumber(C.schar_get(out,sc))
 return {(ffi.string(out,n):gsub(".",function(c)return string.format("%02x",c:byte())end)),tonumber(C.schar_len(sc)),tonumber(C.schar_cells(sc)),tonumber(C.schar_get_first_codepoint(sc))}
end
local function snapshot(g)
 local rows={};for r=0,g.rows-1 do
  local row={};local off=tonumber(g.line_offset[r]);for c=0,g.cols-1 do row[#row+1]={glyph(g.chars[off+c]),tonumber(g.attrs[off+c]),tonumber(g.vcols[off+c])} end;rows[#rows+1]=row
 end;records[#records+1]=rows
end
for _,text in ipairs({'','x','abc','界','é','👩‍💻','سَ','ب','ي','ا','س'..string.rep('َ',12),'ä','😀'}) do
 local sc=C.schar_from_buf(text,#text);records[#records+1]=glyph(sc);records[#records+1]=glyph(C.schar_from_str(text))
end
for _,c in ipairs({0,32,127,128,0x620,0xffff,0x1fffff,0x200000,0x3ffffff}) do records[#records+1]=glyph(C.schar_from_char(c)) end
for _,text in ipairs({'سلام','بَا','سَلام',' abc سلام','سسس','لا','س'..string.rep('َ',14)..'ب'}) do
 local values={};for _,c in ipairs(vim.fn.split(text,[[\zs]])) do values[#values+1]=C.schar_from_str(c) end
 local line=ffi.new('uint32_t[?]',#values);for i,v in ipairs(values) do line[i-1]=v end
 C.line_do_arabic_shape(line,#values);local result={};for i=0,#values-1 do result[#result+1]=glyph(line[i]) end;records[#records+1]=result
end
for _,copy in ipairs({false,true}) do for _,valid in ipairs({false,true}) do
 local g=ffi.new('TestGrid[1]');g[0].throttled=true
 C.grid_alloc(g,4,9,false,true)
 for i=0,35 do g[0].chars[i]=C.schar_from_char(65+i%26);g[0].attrs[i]=i%7;g[0].vcols[i]=i end
 g[0].line_offset[0],g[0].line_offset[3]=g[0].line_offset[3],g[0].line_offset[0]
 C.grid_alloc(g,6,7,copy,valid);snapshot(g[0]);C.grid_alloc(g,3,11,copy,valid);snapshot(g[0]);C.grid_free(g)
end end
for _,width in ipairs({4,9}) do for _,count in ipairs({0,1,2,3}) do for _,insert in ipairs({false,true}) do
 local g=ffi.new('TestGrid[1]');g[0].throttled=true;C.grid_alloc(g,6,9,false,true)
 for i=0,53 do g[0].chars[i]=C.schar_from_char(65+i%26);g[0].attrs[i]=i%7;g[0].vcols[i]=i end
 if insert then C.grid_ins_lines(g,1,count,5,0,width) else C.grid_del_lines(g,1,count,5,0,width) end
 snapshot(g[0]);C.grid_clear_line(g,g[0].line_offset[2]+1,3,true);snapshot(g[0]);C.grid_invalidate(g);snapshot(g[0]);C.grid_free(g)
end end end
for _,text in ipairs({'hello','界x','é 👩‍💻','سلام','ä'..string.rep('́',20),string.char(0xc3),'x\ty',''}) do
 for _,bounded in ipairs({false,true}) do for _,mirror in ipairs({false,true}) do
 local g=ffi.new('TestGrid[1]');g[0].throttled=true;C.grid_alloc(g,2,16,false,true)
 C.screengrid_line_start(g,0,0);C.grid_line_fill(0,16,C.schar_from_char(46),0)
 records[#records+1]=tonumber(C.grid_line_puts(2,text,bounded and #text or -1,0))
 C.grid_line_put_schar(0,C.schar_from_char(65),0);C.grid_line_clear_end(12,16,0,0)
 if mirror then C.grid_line_mirror(16) end;C.grid_line_flush();snapshot(g[0]);C.grid_free(g)
 end end
end
local oldrows,oldcols=C.Rows,C.Columns
for _,rows in ipairs({0,2,40,1001,10000}) do for _,cols in ipairs({0,5,80,10001,20000}) do C.Rows=rows;C.Columns=cols;C.check_screensize();records[#records+1]={tonumber(C.Rows),tonumber(C.Columns)} end end
C.Rows=oldrows;C.Columns=oldcols
local olddisabled=C.RedrawingDisabled
for _,disabled in ipairs({0,1,2}) do C.RedrawingDisabled=disabled;records[#records+1]=C.redrawing() end
C.RedrawingDisabled=olddisabled
local a=ffi.new('int[1]',99);local g=ffi.new('TestGrid[1]');records[#records+1]={tonumber(C.grid_getchar(g,0,0,a)),tonumber(a[0])}
io.stdout:write(vim.json.encode(records));io.stdout:write('\n');vim.cmd('qa!')
