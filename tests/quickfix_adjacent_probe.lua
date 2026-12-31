local ffi=require('ffi');ffi.cdef[[void reovim_qf_adjacent_fixture(int,int,int,int,int,int,int,int,int,int,int*);int reovim_qf_adjacent_position_layout(int*);size_t reovim_qf_adjacent_layout(size_t*,size_t);]]
local lib=ffi.load(os.getenv('REOVIM_API_SNAPSHOT'));local a=ffi.new('int[3]');local b=ffi.new('int[3]');local count=0
local layout=ffi.new('int[5]');local rust=ffi.new('size_t[5]');assert(lib.reovim_qf_adjacent_position_layout(layout)==5);assert(ffi.C.reovim_qf_adjacent_layout(rust,5)==5);for i=0,4 do assert(layout[i]==rust[i])end
for _,variant in ipairs({0,1,2,4,8,16,24,32,40})do
 for op=0,13 do
  for start=0,8 do
   for _,buffer in ipairs({0,1,2,3,4})do
    for _,line in ipairs({-2147483648,-1,0,2,3,5,2147483647})do
     for _,column in ipairs({-2147483648,0,2,2147483647})do
      for _,n in ipairs({-1,0,1,2,10,2147483647})do
       for _,direction in ipairs({-1,1})do
        for linewise=0,1 do
         lib.reovim_qf_adjacent_fixture(0,op,variant,start,buffer,line,column,n,direction,linewise,a)
         lib.reovim_qf_adjacent_fixture(1,op,variant,start,buffer,line,column,n,direction,linewise,b)
         assert(a[0]==b[0]and a[1]==b[1]and a[2]==b[2],vim.inspect({op,variant,start,buffer,line,column,n,direction,linewise,tonumber(a[0]),tonumber(a[1]),tonumber(a[2]),tonumber(b[0]),tonumber(b[1]),tonumber(b[2])}));count=count+1
        end
       end
      end
     end
    end
   end
  end
 end
end
local f=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));f:write(vim.json.encode({cases=count,layout={tonumber(layout[0]),tonumber(layout[1]),tonumber(layout[2]),tonumber(layout[3]),tonumber(layout[4])}}));f:close();vim.cmd('qa!')
