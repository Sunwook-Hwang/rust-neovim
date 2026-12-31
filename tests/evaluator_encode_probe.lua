-- Direct encoder function contracts: outputs and diagnostics, without UI/E2E.
local rows={}
local function check(name,expression)
 vim.v.errmsg=''
 local ok,value=pcall(vim.fn.eval,expression)
 rows[#rows+1]={name,ok,ok and tostring(value) or tostring(value):gsub('0x%x+','ADDRESS'),vim.v.errmsg}
end
local values={'0','-1','9223372036854775807','-9223372036854775807-1','1.25','-0.0','v:true','v:false','v:null',"''","'a''b'","'한글'",'[]','{}','[1,2,[3,4]]',"{'a':1,'z':[2,3]}",'0z00FF.1122'}
for depth=1,24 do values[#values+1]=string.rep('[',depth).."'한글''x'"..string.rep(']',depth) end
for _,number in ipairs({'127','128','255','256','65535','65536','268435455','268435456','-32','-33','-128','-129','-32768','-32769','-2147483648','-2147483649'})do values[#values+1]=number end
for _,size in ipairs({31,32,254,255,256,65534,65535,65536})do
 values[#values+1]="repeat('x',"..size..")"
 values[#values+1]="{'_TYPE':v:msgpack_types.string,'_VAL':[repeat('x',"..size..")] }"
end
for _,size in ipairs({0,1,2,3,4,8,16,254,255,256,65534,65535,65536})do
 values[#values+1]="{'_TYPE':v:msgpack_types.ext,'_VAL':[-128,[repeat('x',"..size..")] ]}"
end
for _,size in ipairs({15,16,255,256})do values[#values+1]='range('..size..')' end
values[#values+1]="str2float('nan')";values[#values+1]="str2float('inf')";values[#values+1]="-str2float('inf')"
values[#values+1]='"\\t\\n\\r\\b\\x01\\\\\\\""'
local types={'nil','boolean','integer','float','string','array','map','ext'}
local payloads={"v:null","0","-2","1.5","'bad'","[]","[1,2]","['a','b']","[[1,2],[3,4]]","[['key',1],['second',[2,3]]]","[1,0,0,123]","[-1,1,2,3]","[127,['binary','line']]","[-128,[]]","[128,['bad']]"}
for _,kind in ipairs(types)do for _,payload in ipairs(payloads)do values[#values+1]="{'_TYPE':v:msgpack_types."..kind..",'_VAL':"..payload.."}" end end
values[#values+1]="{'_TYPE':[1],'_VAL':3}"
values[#values+1]="{'_TYPE':v:msgpack_types.map,'_VAL':[[{'_TYPE':v:msgpack_types.string,'_VAL':['key']},1]]}"
for i,value in ipairs(values)do
 check('string-'..i,'string('..value..')')
 check('json-'..i,'json_encode('..value..')')
 check('msgpack-'..i,'string(msgpackdump(['..value..'],"B"))')
 check('echo-'..i,"execute('echo '..string("..value.."))")
end
vim.cmd("let g:rvi_encode_cycle=[] | call add(g:rvi_encode_cycle,g:rvi_encode_cycle)")
check('cycle-string','string(g:rvi_encode_cycle)')
check('cycle-json','json_encode(g:rvi_encode_cycle)')
check('cycle-msgpack','string(msgpackdump([g:rvi_encode_cycle],"B"))')
check('cycle-echo',"execute('echo g:rvi_encode_cycle')")
vim.cmd("unlet g:rvi_encode_cycle")
vim.cmd("function! RviEncodeFunction(...) dict\nreturn a:000\nendfunction")
for _,value in ipairs({"function('RviEncodeFunction')","function('RviEncodeFunction',[1,'a'])","function('RviEncodeFunction',[1],{'x':2})"})do
 check('function-string-'..value,'string('..value..')')
 check('function-json-'..value,'json_encode('..value..')')
 check('function-msgpack-'..value,'string(msgpackdump(['..value..'],"B"))')
 check('function-echo-'..value,"execute('echo '..string("..value.."))")
end
local file=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));file:write(vim.json.encode(rows));file:close();vim.cmd('qa!')
