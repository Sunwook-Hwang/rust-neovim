-- Direct expression-parser contracts, independent of user config/editor workflows.
local rows={}
local atoms={'0','1','012','0x123','0b101','0o127','18446744073709551615','18446744073709551616','1.0','1.25000','1.5e-2','1.5e+300','1.5e-300','1.5e+9999','1.50E12','1.5.2','1.0foo','g:x','is','isnot','is#Fn','a:b','s:foo#bar','$HOME','$','&l:tabstop','&g:t_XX','&t_AB','&','&&','@a','@','[]','{}','(a)','[a,b,c]','{a:1,b:2}','{x,y->x+y}','a.b','a[1]','a{b}c',[["abc"]], [['a''b']],[["\n\r\t\b\e\f\"\\"]],[["\x80\X01\uF\uFF\uFFF\uFFFF\U1FFFF"]],[["\u\Uxyz\x\777\12\1"]],[["\<C-W>\<*C-H>\<Esc>\<Unknown>"]],[["한🙂\🙂"]],[["unterminated]], [['unterminated]],[["trailing\]],[["\<"]],[["\xZ"]],[["\U7fffffff"]],[["\U80000000"]],[["\Uffffffff"]],[["\x00"]],[["\0"]]}
local ops={'+','-','*','/','%','.','==','!=','==#','!=?','=~','!~','>','>=','<','<=','is','isnot','is#','isnot?','||','&&',',',':','?','->','=','+=','-=','.=','!#','=#'}
local fixtures={}
for _,a in ipairs(atoms)do fixtures[#fixtures+1]=a end
for _,op in ipairs(ops)do for _,a in ipairs({'1','g:x',[["x"]],'[1,2]','a.b'})do fixtures[#fixtures+1]=a..' '..op..' '..a;fixtures[#fixtures+1]='1 '..op..' 2 '..op..' 3';fixtures[#fixtures+1]='('..a..' '..op..' 2) * 3' end end
for _,a in ipairs(atoms)do fixtures[#fixtures+1]='['..a..',1]';fixtures[#fixtures+1]='a?'..a..':2';fixtures[#fixtures+1]='Fn('..a..',2)' end
for _,byte in ipairs({0,1,8,9,10,11,26,27,31,32,127,128,255})do fixtures[#fixtures+1]='1'..string.char(byte)..'2' end
local seed=1234567
local pieces={'a','1','2',' ',':','?',',','[',']','{','}','(',')','+','-','*','.','"','\'','&','@','$','is','==','||','\t'}
for _=1,1200 do local out={};for _=1,12 do seed=(seed*48271)%2147483647;out[#out+1]=pieces[seed%#pieces+1]end;fixtures[#fixtures+1]=table.concat(out)end
local function canon(v)
 local t=type(v)
 if t=='string'then local b={};for i=1,#v do b[#b+1]=('%02x'):format(v:byte(i))end;return{'string',table.concat(b)}end
 if t=='number'and(v~=v or math.abs(v)==math.huge)then return{'number',tostring(v)}end
 if t=='table'then local keys={};for k in pairs(v)do keys[#keys+1]=k end;table.sort(keys,function(a,b)return type(a)..tostring(a)<type(b)..tostring(b)end);local out={};for _,k in ipairs(keys)do out[#out+1]={canon(k),canon(v[k])}end;return{'table',out}end
 return{t,v}
end
local excluded={}
local file=assert(io.open(os.getenv('REOVIM_EXCLUDED') or 'tests/evaluator_parser_native_crashes.json'));excluded=vim.json.decode(file:read('*a'));file:close()
for _,flags in ipairs({'','m','E','l','mE','lE','ml','mlE'})do for index,expr in ipairs(fixtures)do
 if not os.getenv('REOVIM_ONLY') or os.getenv('REOVIM_ONLY')==flags..':'..index then
 if os.getenv("REOVIM_TRACE") then io.stderr:write(flags..":"..index..":"..vim.inspect(expr).."\n");io.stderr:flush() end
 if excluded[flags..':'..index] and not os.getenv('REOVIM_ONLY') then rows[#rows+1]={index,flags,'native-reference-crash'} else
 local ok,result=pcall(vim.api.nvim_parse_expression,expr,flags,true)
 rows[#rows+1]={index,flags,ok,canon(result)}
 end
 end
end end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(rows));f:close();print('parser contracts: '..#rows);vim.cmd('qa!')
