local rows={}
local function snapshot(groups)
 local out={}
 for id,nodes in pairs(groups)do
  local x={};for _,node in ipairs(nodes)do x[#x+1]={node:range(true)}end
  out[#out+1]={id,x}
 end
 table.sort(out,function(a,b)return a[1]<b[1]end);return out
end
for _,count in ipairs({0,1,2,3,8,16,17,32,64,128})do
 for _,mode in ipairs({'same','alternating','paired','wide','sparse'})do
  local names,children={},{}
  if mode=='sparse' then for i=1,20 do children[#children+1]='(identifier)? @unused'..i end end
  for i=1,count do
   names[#names+1]='value'..i
   local id=mode=='same' and 1 or mode=='alternating' and i%2 or mode=='paired' and math.floor((i-1)/2)%32 or i
   children[#children+1]='(identifier) @group'..id
  end
  local text=count==0 and 'local a=1' or 'local '..table.concat(names,',')..'=1\nlocal unicode="한글🙂é"'
  local pattern=count==0 and '(variable_list)' or '(variable_list . '..table.concat(children,' . ')..' .)'
  local parser=vim.treesitter.get_string_parser(text,'lua');local tree=parser:parse()[1]
  local query=vim.treesitter.query.parse('lua',pattern)
  local cursor=vim._create_ts_querycursor(tree:root(),query.query,{start_row=0,start_col=0,end_row=2,end_col=0,match_limit=256})
  local match=assert(cursor:next_match(),pattern)
  local expected=snapshot(match:captures());local retained=match:captures()
  for loop=1,30 do
   local groups=match:captures();assert(vim.deep_equal(snapshot(groups),expected))
   -- Altering a returned group cannot change a subsequent fresh result.
   for k,nodes in pairs(groups)do nodes[1]=nil;groups[k]=false end
   collectgarbage('collect');assert(vim.deep_equal(snapshot(retained),expected))
  end
  match=nil;cursor=nil;query=nil;tree=nil;parser=nil;collectgarbage('collect')
  assert(vim.deep_equal(snapshot(retained),expected))
  rows[#rows+1]={count=count,mode=mode,result=snapshot(retained)}
 end
end
vim.fn.writefile({vim.json.encode(rows)},vim.env.REOVIM_REPORT)
