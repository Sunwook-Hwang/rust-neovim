-- Function-level comparison of formatting, codecs and fuzzy matching.
local ffi = require('ffi')
ffi.cdef[[int vim_snprintf(char *,size_t,const char *,...); int fuzzy_match_str(char *,const char *);]]
local report={}
local function hex(text) return (text:gsub('.',function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label,fn)
  local ok,value=pcall(fn)
  report[#report+1]={hex(label),hex(vim.inspect({ok,value}))}
end
local formats={'%d','%u','%x','%X','%o','%b','%B','%hd','%hu','%ld','%lu','%lld','%llu','%zd','%zu'}
local flags={'','+',' ','0','-','#','+#','-0','+ ','#0'}
local widths={'','1','8','30'}
local precisions={'','.0','.1','.6','.20'}
for _,fmt in ipairs(formats) do
  for _,flag in ipairs(flags) do
    for _,width in ipairs(widths) do
      for _,precision in ipairs(precisions) do
        local pattern='%'..flag..width..precision..fmt:sub(2)
        for _,value in ipairs({-2147483648,-32768,-1,0,1,32767,2147483647}) do
          record('integer '..pattern..' '..value,function() return vim.fn.printf(pattern,value) end)
        end
      end
    end
  end
end
for _,spec in ipairs({'f','F','e','E','g','G'}) do
  for _,flag in ipairs(flags) do
    for _,precision in ipairs({'','.0','.1','.8','.40','.500'}) do
      for _,value in ipairs({0,-0.0,1,-1,1.1,0.0001,0.001,1e7,1e-100,1e100,1e307,math.huge,-math.huge,0/0}) do
        local pattern='%'..flag..'30'..precision..spec
        record('float '..pattern..' '..tostring(value),function() return vim.fn.printf(pattern,value) end)
      end
    end
  end
end
for _,spec in ipairs({'s','S','c','%'}) do
  for _,flag in ipairs(flags) do
    for _,precision in ipairs({'','.0','.1','.2','.10'}) do
      for _,value in ipairs({'','a','한🙂','áb','\255\128','a\0b',0,65,255,{},vim.empty_dict()}) do
        local pattern='%'..flag..'12'..precision..spec
        record('text '..pattern..' '..vim.inspect(value),function() return vim.fn.printf(pattern,value) end)
      end
    end
  end
end
for _,fmt in ipairs({'%2$d %1$d','%1$d:%1$x','%2$*1$d','%3$*1$.*2$f','%1$d %d','%0$d','%3$d','%1$s %1$d','%1$%','%*2$d','%2$.*1$f','abc%','%q','%1048577d','%*d','%.*f'}) do
  for _,args in ipairs({{}, {4}, {4,12}, {4,2,1.125}, {'str',{},true}}) do
    record('positional '..fmt..vim.inspect(args),function() return vim.fn.printf(fmt,unpack(args)) end)
  end
end
-- A va_list path with each correctly promoted native argument type and truncation.
for _,size in ipairs({0,1,2,5,12,100}) do
  for _,test in ipairs({
    {'%d|%x|%hd',ffi.new('int',-123),ffi.new('unsigned',0xffffffff),ffi.new('int',65535)},
    {'%ld|%lld|%zu',ffi.new('long',-456),ffi.new('long long',-789),ffi.new('size_t',123)},
    {'%2$d:%1$d',ffi.new('int',12),ffi.new('int',34)},
    {'%3$*1$.*2$f',ffi.new('int',12),ffi.new('int',3),ffi.new('double',1.125)},
    {'%c|%s|%.2s',ffi.new('int',0),ffi.cast('const char *','abc'),ffi.cast('const char *','한🙂')},
    {'%p',ffi.cast('void *',0)},
  }) do
    record('native '..size..' '..test[1],function()
      local buf=ffi.new('char[128]');ffi.fill(buf,128,90)
      local length=ffi.C.vim_snprintf(buf,size,test[1],unpack(test,2))
      return {length,ffi.string(buf,math.max(size,1))}
    end)
  end
end
for _,length in ipairs({0,1,2,3,4,5,6,7,8,31,32,55,56,63,64,65,127,128,129,1000,8192}) do
  local bytes={};for i=1,length do bytes[i]=string.char((i*73+length)%256) end
  local value=table.concat(bytes)
  record('base64 '..length,function() local encoded=vim.base64.encode(value);return {encoded,vim.base64.decode(encoded)} end)
  record('sha '..length,function() return vim.fn.sha256(value:gsub('\0','x')) end)
end
for _,value in ipairs({'','A','AAA','AAAA','AA==','AAA=','A===','====','AQ==','AR==','AQ=Z','A\0AA','AA\n=','////','++++','aGVsbG8=','aGVsbG8=\n'}) do
  record('decode '..hex(value),function() return vim.base64.decode(value) end)
end
local strings={'','abc','ABC','a-b_c','/usr/local/bin','fooBar','한글🙂','áb','xxabcd','a.b.c','abcd ab cd','func','<func>'}
local patterns={'','a','A','ab','Ab','a b','a\tb','abc','한🙂','á','foB','/ub','zz'}
for _,pattern in ipairs(patterns) do
  for _,sequence in ipairs({false,true}) do
    record('fuzzy '..pattern..tostring(sequence),function() return vim.fn.matchfuzzypos(strings,pattern,sequence and {matchseq=1} or {}) end)
  end
  for _,value in ipairs(strings) do
    record('score '..value..' '..pattern,function() return ffi.C.fuzzy_match_str(ffi.cast('char *',value),pattern) end)
  end
  record('dictionary '..pattern,function() return vim.fn.matchfuzzypos({{name='abc'},{name='a b'},{name=123}},pattern,{key='name'}) end)
  record('callback '..pattern,function() return vim.fn.matchfuzzypos({{name='abc'},{name='a b'}},pattern,{text_cb=function(item) return item.name end}) end)
end
-- Direct grapheme connection: malformed/legacy bytes and option-dependent Arabic clusters.
local corpus={'á___B','👩‍👩‍👧___B','لاأإآ___B','Σσς___B','\xc0\x80___B','\xed\xa0\x80___B','\xf8\x80\x80\x80\x80___B','\xfc\x80\x80\x80\x80\x80___B'}
for byte=1,255 do corpus[#corpus+1]='a'..string.char(byte)..'___B' end
for _,casemap in ipairs({'internal,keepascii','internal',''}) do
 vim.o.casemap=casemap
 for _,arabic in ipairs({false,true}) do
  for _,bidi in ipairs({false,true}) do
   vim.o.arabicshape=arabic;vim.o.termbidi=bidi
   for index,value in ipairs(corpus) do
    for _,pattern in ipairs({'ab','B',value:sub(1,2)}) do
     record('bytes/options '..casemap..tostring(arabic)..tostring(bidi)..' '..index..' '..hex(pattern),function() return ffi.C.fuzzy_match_str(ffi.cast('char *',value),pattern) end)
    end
   end
  end
 end
end
local file=assert(io.open(os.getenv('REOVIM_REPORT'),'w'));file:write(vim.json.encode(report));file:close();vim.cmd('qa!')
