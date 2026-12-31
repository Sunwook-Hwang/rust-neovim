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

ffi.cdef[[extern int *linebuf_attr;extern uint32_t *linebuf_char;extern int *linebuf_vcol;
int syn_name2attr(const char *);int hl_combine_attr(int,int);]]
local C=ffi.C;vim.o.termguicolors=true
vim.api.nvim_set_hl(0,'FPBG',{bg='#234567'})
vim.api.nvim_set_hl(0,'FPFG',{fg='#fedcba',bold=true})
vim.api.nvim_set_hl(0,'FPFG2',{fg='#77cc11',italic=true})
local bg,a,b=C.syn_name2attr('FPBG'),C.syn_name2attr('FPFG'),C.syn_name2attr('FPFG2');assert(bg>0 and a>0 and b>0)
local rows,contracts={},{};local loops=tonumber(vim.env.GRID_LOOPS)or 20000
local g=ffi.new('TestGrid[1]');g[0].throttled=true
for _,width in ipairs({8,32,160,512})do
 C.grid_alloc(g,1,width,false,true)
 C.screengrid_line_start(g,0,0);C.grid_line_fill(0,width,32,0);C.grid_line_flush()
 for _,mode in ipairs({'clean','left','right','all'})do
  local attrs=ffi.new('int[?]',width)
  for i=0,width-1 do
   attrs[i]=0
   C.linebuf_char[i]=32;C.linebuf_vcol[i]=-1
  end
  local flip=32
  local space=ffi.new("uint32_t[?]",width);local letter=ffi.new("uint32_t[?]",width)
  for i=0,width-1 do space[i]=32;letter[i]=97 end
  local function run()
   flip=flip==32 and 97 or 32
   if mode=="left"then C.linebuf_char[0]=flip elseif mode=="right"then C.linebuf_char[width-1]=flip elseif mode=="all"then ffi.copy(C.linebuf_char,flip==32 and space or letter,width*4)end
   -- Identical fixture reset cost in every artifact, included in this interval.
   ffi.copy(C.linebuf_attr,attrs,width*4)
   C.grid_put_linebuf(g,0,0,0,width,width,0,0,-1,0)
   return tonumber(g[0].chars[mode=="left"and 0 or width-1])
  end
  for _=1,1000 do run()end
  local sum=0;local start=vim.uv.hrtime();for _=1,loops do sum=sum+run()end
  assert(sum==(mode=="clean"and 32*loops or (loops/2)*(32+97)),mode)
  rows[#rows+1]={condition='bg0/'..width..'/'..mode,ns=(vim.uv.hrtime()-start)/loops,checksum=sum}
  local out={};for i=0,width-1 do out[#out+1]=tonumber(g[0].attrs[i]);assert(out[#out]==attrs[i])end
  contracts[#contracts+1]={width,mode,out}
 end
end
C.grid_free(g);vim.fn.writefile({vim.json.encode({rows=rows,contracts=contracts})},assert(vim.env.REOVIM_REPORT));vim.cmd('qa!')
