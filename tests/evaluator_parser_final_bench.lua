-- Production API timing includes AST conversion/allocation and Lua overhead.
local specs={
 {'integer','123456789','',2000},
 {'float','1234.567890e-5','',2000},
 {'operators',string.rep('1+2*3-',20)..'4','',500},
 {'list','['..string.rep('1,',127)..'2]','',250},
 {'ascii-string','"'..string.rep('abc\\n\\x41 ',128)..'"','',250},
 {'unicode-string','"'..string.rep('한🙂\\u20ac ',128)..'"','',250},
 {'lambda','{x,y->x?Fn(y,[1,2]):x+y}','',1000},
 {'assignment','[{x},y]=[1,2]','l',1000},
 {'invalid','[a?b,Fn(1,2]','',1000},
}
for _,n in ipairs({16,256,4096})do
 specs[#specs+1]={'plain-ascii-'..n,'"'..string.rep('a',n)..'"','',500}
 specs[#specs+1]={'plain-unicode-'..n,"'"..string.rep('한🙂',n).."'",'',250}
end
local rows={}
for _,spec in ipairs(specs)do for _,hl in ipairs({false,true})do
 collectgarbage('collect');for _=1,30 do vim.api.nvim_parse_expression(spec[2],spec[3],hl)end
 local checksum=0;local begin=vim.uv.hrtime()
 for _=1,spec[4]do local ast=vim.api.nvim_parse_expression(spec[2],spec[3],hl);checksum=checksum+ast.len end
 rows[#rows+1]={name=spec[1]..':'..tostring(hl),ns=(vim.uv.hrtime()-begin)/spec[4],iterations=spec[4],checksum=checksum}
end end
local f=assert(io.open(assert(os.getenv('REOVIM_REPORT')),'w'));f:write(vim.json.encode(rows));f:close();vim.cmd('qa!')
