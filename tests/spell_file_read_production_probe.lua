local f=require('ffi');f.cdef[[
typedef struct spell_read_header {struct spell_read_header *next;char *name;char *filename;bool add;uint8_t *fbytes;int flength;int *findexes;uint8_t *kbytes;int *kindexes;uint8_t *pbytes;int *pindexes;} SpellReadHeader;
SpellReadHeader *spell_load_file(char *,char *,SpellReadHeader *,bool);SpellReadHeader *slang_alloc(char *);void slang_free(SpellReadHeader *);void init_spell_chartab(void);extern SpellReadHeader *first_lang;
]]
local root=vim.env.REOVIM_SPELL_ROOT;local records={}
local function u16(n)return string.char(math.floor(n/256)%256,n%256)end
local function u32(n)return string.char(math.floor(n/16777216)%256,math.floor(n/65536)%256,math.floor(n/256)%256,n%256)end
local function section(id,s,required)return string.char(id,required and 1 or 0)..u32(#s)..s end
local empty=u32(0)..u32(0)..u32(0);local header='VIMspell'..string.char(50)
local cases={{'empty',''},{'magic','VIMspelx'},{'old','VIMspell'..string.char(49)},{'new','VIMspell'..string.char(51)},{'minimal',header..'\255'..empty},{'word',header..'\255'..u32(2)..'\1\0'..u32(0)..u32(0)},{'shared',header..'\255'..u32(6)..'\2a\1\0\0\3b\1\0'..u32(0)..u32(0)}}
local sections={{0,'usgb'},{0,string.rep('x',17)},{0,'us\0gb'},{1,'\0\0\0'},{1,'\1\3\0\1a'},{1,'\0\0\1a'},{2,"'-"},{3,u16(2)..'\0\1a'},{3,u16(0)},{3,u16(1)..'\1\0'},{4,u16(1)..'\2ab\2cd'},{4,u16(1)..'\0'},{5,'\7'..u16(1)..'\4a(b)\1x'},{6,u16(6)..'ĀĂĀ'..u16(3)..'abc'},{6,u16(1)..'a'..u16(0)},{7,'aα/bβ/c界/'},{7,'αα/'},{8,'\2\1\3a[bc]/a*b+'},{8,'\2\1\3\0\0'..u16(0)..'a['},{9,'aeiou/aa/界'},{10,''},{11,string.rep('\0',8)},{12,u16(1)..'\1a\1b'},{13,'hello\0world\0hello\0'},{14,''},{15,'test dictionary info'},{16,''},{99,'ignored'}}
for i,s in ipairs(sections)do cases[#cases+1]={'section-'..i,header..section(s[1],s[2])..'\255'..empty}end
cases[#cases+1]={'unknown-required',header..section(99,'ignored',true)..'\255'..empty}
local combined=header..section(0,'usgb')..section(4,u16(1)..'\1a\1b')..section(7,'aα/bβ/')..section(8,'\2\1\3ab')..section(13,'hello\0')..'\255'..u32(2)..'\1\0'..u32(0)..u32(0)
for n=0,#combined do cases[#cases+1]={'truncated-'..n,combined:sub(1,n)}end
cases[#cases+1]={'deep',header..'\255'..u32(512)..string.rep('\1a',255)..'\1\0'..u32(0)..u32(0)}
local function snapshot(p)
 if p==nil then return false end
 local result={add=p.add,length=p.flength,name=p.name~=nil and f.string(p.name)or false,filename=p.filename~=nil and f.string(p.filename):gsub(root,'<root>')or false}
 if p.fbytes~=nil then result.bytes={f.string(p.fbytes,p.flength):byte(1,-1)};result.indexes={};for i=0,p.flength-1 do result.indexes[#result.indexes+1]=tonumber(p.findexes[i])end end
 return result
end
for _,case in ipairs(cases)do
 for _,reuse in ipairs({false,true})do
  f.C.init_spell_chartab();local filename=root..'/read-'..case[1]..'.add.spl';local file=assert(io.open(filename,'wb'));file:write(case[2]);file:close();local name=f.new('char[?]',#filename+1,filename);local lang=f.new('char[16]','fixture');local old=reuse and f.C.slang_alloc(f.new('char[4]','old'))or nil;vim.v.errmsg=''
  local ok,p=pcall(f.C.spell_load_file,name,reuse and nil or lang,old,false);local error=vim.v.errmsg:gsub(root,'<root>');local state=ok and snapshot(p)or false;local partial=reuse and snapshot(old)or false
  records[#records+1]={case[1],reuse,ok,not ok and tostring(p):gsub(root,'<root>')or false,error,f.string(lang),state,partial}
  if old~=nil then f.C.slang_free(old)elseif ok and p~=nil then assert(f.C.first_lang==p);f.C.first_lang=p.next;f.C.slang_free(p)end
 end
end
for _,silent in ipairs({false,true})do for _,verbose in ipairs({0,3})do vim.o.verbose=verbose;vim.v.errmsg='';local filename=root..'/missing-file.spl';local lang=f.new('char[16]','fixture');local p=f.C.spell_load_file(f.new('char[?]',#filename+1,filename),lang,nil,silent);records[#records+1]={'missing',silent,verbose,p==nil,f.string(lang),vim.v.errmsg:gsub(root,'<root>')}end end
vim.o.verbose=0;vim.fn.writefile({vim.json.encode(records)},vim.env.REOVIM_REPORT);vim.cmd('qa!')
