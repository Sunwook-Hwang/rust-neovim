local f=require('ffi');f.cdef[[int reovim_spell_file_read_fixture(int,const char *,size_t,int,uint64_t *);const char *reovim_spell_file_read_last(void);int reovim_spell_file_read_default(uint64_t *);]]
local lib=f.load(vim.env.REOVIM_SPELL_LIBRARY);_G.reader_library=lib;local count=f.new('uint64_t[1]');local conditions=0
local function u16(n)return string.char(math.floor(n/256)%256,n%256)end
local function u32(n)return string.char(math.floor(n/16777216)%256,math.floor(n/65536)%256,math.floor(n/256)%256,n%256)end
local function counted(s,n)return(n==2 and u16(#s)or string.char(#s))..s end
local function test(kind,s,option)
 assert(lib.reovim_spell_file_read_fixture(kind,s,#s,option or 0,count)==1,kind..':'..vim.inspect(s)..':'..f.string(lib.reovim_spell_file_read_last()));conditions=conditions+1
end
local function truncate(kind,s,option)for n=0,#s do test(kind,s:sub(1,n),option)end end
local function run()
 test(16,'');truncate(0,'VIMspell');test(0,'VIMspelx');test(0,'VIMspell\255')
 for _,s in ipairs({'','a','a\0b','界α','\255\192\128'})do truncate(1,counted(s,1),1);truncate(1,counted(s,2),2)end
 for _,s in ipairs({'','us','usgb','usgbcaaufrdenljp','us\0gb',string.rep('x',17)})do truncate(2,s)end
 for _,s in ipairs({'\0\0\0','\1\3\0\1a','\2\1\2'..u16(4)..'A界','\0\0\1a','\1\0\0\0'})do truncate(3,s)end
 for _,s in ipairs({u16(0),u16(1)..'\0',u16(3)..'\0'..counted('a',1)..counted('界',1),u16(1)..'\1\0',u16(1)..'\254'})do truncate(4,s)end
 for _,s in ipairs({u16(0),u16(1)..counted('ab',1)..counted('cd',1),u16(3)..counted('界',1)..counted('x',1)..counted('a',1)..counted('b',1)..counted('ar',1)..counted('z',1),u16(1)..'\0',u16(1)..counted('a',1)..'\0'})do truncate(5,s)end
 local rules={{'a','b'},{'a(αβ)^','x'},{'b2<',''},{'α','a'},{'b','β'},{'a3','x'},{'界(-^','界'},{'á','c'},{'\255','x'},{'',''}}
 for _,flags in ipairs({0,1,2,4,7,255})do local s=string.char(flags)..u16(#rules);for _,r in ipairs(rules)do s=s..counted(r[1],1)..counted(r[2],1)end truncate(6,s)end
 for _,s in ipairs({'','a\0','hello\0world\0','a\0a\0界\0','missing',string.rep('a',253)..'\0',string.rep('a',254)..'\0'})do truncate(7,s)end
 for _,pair in ipairs({{'',''},{'abc','xyz'},{'α界ĀĂ','aβBC'},{'ĀĂĀ','abc'},{'ĀĂĀ','\192\128bc'},{'á','AB'},{'abc','a'},{'\255\192\128','abc'}})do
 local s=counted(pair[1],2)..counted(pair[2],2);truncate(8,s);test(10,pair[1]..'\0'..pair[2],#pair[1]+1)
 end
 for _,s in ipairs({'','\0','\2\1','\2\1\3ab','\2\1\3a[bc]/a*b+','\2\1\3\0\7'..u16(2)..counted('ab',1)..counted('cd',1)..'a[bc]','\2\1\3\0\0'..u16(0)..'a~b','\2\1\3\0\0'..u16(1)..'\0'})do truncate(9,s)end
 for _,s in ipairs({'','abc','á界α','ĀĂĀ','\255\192\128','aaa/bbb/αβγ/界語/','aα/bβ/c界/','αα/'})do test(11,s);test(12,s);test(15,s)end
 local trees={'\1\0','\2ab\1\0\1\0','\1a\2\0b\1\0','\2a\1\0\0\3b\1\0','\2\0\0','\1\2\1\3','\1\3\32\1\4','\1\1\0\0\1x'}
 for _,s in ipairs(trees)do truncate(13,u32(2)..s,0);truncate(13,u32(7)..s,0);truncate(14,s,0);truncate(13,u32(7)..s,2)end
 for _,n in ipairs({0,1,2,3,7,100})do truncate(13,u32(n)..'\1\0',0)end
 test(10,string.rep('Ā',128)..'\0'..string.rep('b',128),#string.rep('Ā',128)+1)
 test(10,string.rep('Ā',128)..'\0'..'\192\128'..string.rep('b',127),#string.rep('Ā',128)+1)
 for _,depth in ipairs({0,253,254,255})do test(14,'\1\0',depth)end
 local deep=string.rep('\1a',255)..'\1\0';test(13,u32(512)..deep,0);test(14,deep,0)
 assert(lib.reovim_spell_file_read_default(count)==1,f.string(lib.reovim_spell_file_read_last()));conditions=conditions+1
end
jit.off(run,true);run();vim.fn.writefile({vim.json.encode({comparisons=tonumber(count[0]),conditions=conditions})},vim.env.REOVIM_REPORT);vim.cmd('qa!')
