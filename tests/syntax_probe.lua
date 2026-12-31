-- Syntax execution and cache invalidation are compared through both editors.
local report = {}
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, ok, vim.inspect(value):gsub('.', function(c) return ('%02x'):format(c:byte()) end)}
end
local function snapshot()
  local out = {}
  for _, row in ipairs({1, 7, 3, 12, 2, 5, 10, 4, 9, 6, 11, 8}) do
    local text = vim.fn.getline(row)
    for col = 1, #text + 1 do
      local id = vim.fn.synID(row, col, 0)
      local trans = vim.fn.synID(row, col, 1)
      local stack = {}
      for _, sid in ipairs(vim.fn.synstack(row, col)) do stack[#stack+1] = vim.fn.synIDattr(sid, 'name') end
      out[#out+1] = {row, col, vim.fn.synIDattr(id, 'name'), vim.fn.synIDattr(trans, 'name'), stack, vim.fn.synconcealed(row, col)}
    end
  end
  return out
end
local lines = {'TODO keyword extend display fold', '<outer TODO child>', 'multi start {', 'child é 한글🙂', 'escaped \\} still', '} end', 'BEGIN', 'nested TODO', 'END', '', 'next   child', 'abbreviated abbreviation'}
local setup = {
  'syntax case match', 'syntax keyword RKeyword TODO keyword ab[breviated]',
  'syntax keyword RChild child contained', 'syntax cluster RCluster contains=RKeyword,RChild',
  'syntax region ROuter matchgroup=RDelimiter start=/<outer/ end=/>/ contains=@RCluster keepend',
  'syntax region RMulti start=/{/ skip=/\\\\}/ end=/}/ contains=RChild,RKeyword fold',
  'syntax region RBegin start=/BEGIN/ end=/END/ contains=ROuter,RKeyword',
  'syntax match RNext /next/ nextgroup=RChild skipwhite skipnl skipempty',
  'syntax match RZero /\\zechild/ nextgroup=RChild',
  'syntax match RConceal /한글/ conceal cchar=界',
  'highlight link RKeyword Statement', 'highlight link RChild Type',
}
for _, engine in ipairs({1, 2}) do
  vim.o.regexpengine = engine
  vim.cmd('enew!')
  vim.api.nvim_buf_set_lines(0,0,-1,false,lines)
  vim.cmd('syntax clear')
  for _, command in ipairs(setup) do record(engine..':'..command, function() vim.cmd(command); return true end) end
  record(engine..':recognition', snapshot)
  record(engine..':listing', function() return vim.fn.execute('syntax list') end)
  record(engine..':folds', function() vim.wo.foldmethod='syntax'; vim.wo.foldenable=true; vim.cmd('normal! zM'); local out={};for row=1,12 do out[#out+1]={vim.fn.foldlevel(row),vim.fn.foldclosed(row),vim.fn.foldclosedend(row)} end;return out end)
  for _, change in ipairs({{3,'no start'}, {3,'multi start {'}, {6,'still child'}, {6,'} end'}, {1,'todo TODO'}, {7,'nothing'}, {7,'BEGIN'}}) do
    record(engine..':edit:'..change[1]..':'..change[2], function() vim.fn.setline(change[1],change[2]); return snapshot() end)
  end
  for _, command in ipairs({'syntax case ignore','syntax iskeyword @,48-57,_,192-255','syntax iskeyword clear','syntax cluster RCluster add=RBegin','syntax cluster RCluster remove=RChild','syntax cluster RCluster contains=RKeyword','syntax sync minlines=2 maxlines=8 linebreaks=1','syntax sync fromstart','syntax sync ccomment ROuter','syntax sync match RSync grouphere RMulti /multi/','syntax sync clear RSync','syntax spell toplevel','syntax spell notoplevel','syntax spell default','syntax cluster Spell contains=RKeyword','syntax cluster NoSpell contains=RChild','syntax conceal on','syntax conceal off','syntax foldlevel minimum','syntax foldlevel start'}) do
    record(engine..':state:'..command,function() vim.cmd(command); return snapshot() end)
  end
  record(engine..':ownsyntax',function() vim.cmd('vsplit');vim.cmd('ownsyntax');vim.cmd('syntax keyword RPrivate child');local private=snapshot();vim.cmd('wincmd p');local shared=snapshot();vim.cmd('only!');return {private,shared} end)
  record(engine..':completion',function() local out={};for _,line in ipairs({'syntax ','syntax sync ','syntax list R','syntax cluster @R','syntax clear R','syntax match R','syntax case ','syntax spell '}) do out[#out+1]=vim.fn.getcompletion(line,'cmdline') end;return out end)
  record(engine..':profile-reset',function() vim.cmd('syntime on');snapshot();vim.cmd('syntime clear');local text=vim.fn.execute('syntime report');vim.cmd('syntime off');return text end)
  for _, command in ipairs({
    'syntax keyword RBad contains=RChild bad', 'syntax keyword RBad bad[', 'syntax keyword RBad bad[x]tail',
    'syntax match RBad /x/ cchar=\1', 'syntax match RBad /x/ grouphere NONE',
    'syntax match RBad /x/ contains=', 'syntax match RBad /x/ nextgroup=ALL',
    'syntax match RBad /x/ contains=RKeyword,ALLBUT', 'syntax match RBad /x/ contains=NoSuch.*',
    'syntax match RBad /unterminated', 'syntax match RBad /x/garbage',
    'syntax region RBad start=/x/', 'syntax region RBad start /x/ end=/y/',
    'syntax region RBad start=/x/ skip=/a/ skip=/b/ end=/y/',
    'syntax sync match RBad grouphere Unknown /x/', 'syntax sync nonsense', 'syntax sync minlines=bad',
    'syntax case wrong', 'syntax spell wrong', 'syntax foldlevel wrong', 'syntax clear @NoSuch',
    'syntax cluster RBad contains=RKeyword nextgroup=RChild',
    'if 0 | syntax keyword RSkip Foo contained | endif',
    'if 0 | syntax match RSkip /x/ contains=@RCluster | endif',
    'if 0 | syntax region RSkip start=/x/ end=/y/ | endif',
    'syntax match RRegex /child/ contains=R.*,NewGroup',
    'syntax match ROffset /child/ms=s+1,me=e-1,hs=s+1,he=e-1',
    'syntax region RExternal start=/\\z(BEGIN\\)/ end=/\\z1/ oneline',
    'syntax sync linecont /\\$/', 'syntax sync linecont /x/',
  }) do record(engine..':parse:'..command,function() vim.cmd(command);return snapshot() end) end
  record(engine..':deep-capture-state',function()
    vim.cmd('enew!')
    vim.cmd('syntax clear')
    local text={}
    for depth=1,12 do
      text[#text+1]='OPEN'..depth
      vim.cmd(('syntax region RDepth%d start=/\\z(OPEN%d\\)/ end=/CLOSE\\z1/ contains=RDepth%d'):format(depth,depth,depth+1))
    end
    text[#text+1]='é 한글🙂 deepest'
    for depth=12,1,-1 do text[#text+1]='CLOSEOPEN'..depth end
    vim.api.nvim_buf_set_lines(0,0,-1,false,text)
    vim.cmd('syntax sync fromstart')
    local out,peak={},0
    for pass=1,3 do
      for row=#text,1,-1 do
        local stack={}
        vim.fn.synID(row,1,0)
        for _,id in ipairs(vim.fn.synstack(row,1)) do stack[#stack+1]=vim.fn.synIDattr(id,'name') end
        peak=math.max(peak,#stack)
        out[#out+1]={row,stack}
      end
      vim.fn.setline(13,pass==2 and 'changed' or text[13])
    end
    assert(peak>=12,'deep syntax fixture did not exercise dynamic saved state')
    return out
  end)
  record(engine..':recursive-cluster',function()
    vim.cmd('syntax cluster RRecursive contains=@RRecursive')
    vim.cmd('syntax match RRecursiveItem /OPEN/ contains=@RRecursive')
    return vim.fn.synIDattr(vim.fn.synID(1,2,1),'name')
  end)
  record(engine..':clear',function() vim.cmd('syntax clear');return snapshot() end)
end
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
