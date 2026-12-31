-- Spelling suggestions: every 'spellsuggest' method over fixtures with affixes, compounds,
-- REP/MAP/SAL items, keep-case words, regions, banned and rare words.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  local text = vim.inspect({ok, value})
  text = text:gsub('[^%s"\']*/tmp[%w_]+/', '<cwd>/')
  report[#report + 1] = {label, hex(text)}
end
vim.o.encoding = 'utf-8'
vim.fn.mkdir('spell', 'p')
vim.fn.writefile({'SET UTF-8', 'TRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\'', 'MIDWORD \'',
  'PFX A Y 1', 'PFX A 0 re .', 'PFX U Y 1', 'PFX U 0 un .',
  'SFX S Y 2', 'SFX S 0 s [^sxy]', 'SFX S y ies y', 'SFX D Y 2', 'SFX D 0 ed [^e]', 'SFX D 0 d e', 'SFX G Y 2', 'SFX G e ing e', 'SFX G 0 ing [^e]',
  'REP 4', 'REP f ph', 'REP ph f', 'REP k ch', 'REP shun tion',
  'MAP 3', 'MAP a\195\160\195\161', 'MAP e\195\169\195\168', 'MAP c\195\167',
  'SAL AH(AEIOUY)-^ *H', 'SAL A(HR)- _', 'SAL A^ *A', 'SAL A _', 'SAL B B', 'SAL CH X', 'SAL C(EIY)- S', 'SAL C K', 'SAL D T', 'SAL E^ *E', 'SAL E _',
  'SAL F F', 'SAL G K', 'SAL H^ H', 'SAL H _', 'SAL I^ *I', 'SAL I _', 'SAL J K', 'SAL K K', 'SAL L L', 'SAL M M', 'SAL N N', 'SAL O^ *O', 'SAL O _',
  'SAL PH F', 'SAL P P', 'SAL Q K', 'SAL R R', 'SAL S S', 'SAL TH 0', 'SAL T T', 'SAL U^ *U', 'SAL U _', 'SAL V F', 'SAL W^ W', 'SAL W _', 'SAL X KS',
  'SAL Y^ Y', 'SAL Y _', 'SAL Z S',
  'COMPOUNDFLAG c', 'COMPOUNDMIN 3', 'KEEPCASE k', 'RARE r', 'BAD b', 'NEEDAFFIX n', ''}, 'en.aff', 'b')
vim.fn.writefile({'40', 'apple/S', 'bake/DGSA', 'berry/S', 'photo/Sc', 'graph/SDGc', 'station/S', 'nation/S', 'character/S', 'the', 'then', 'there',
  'their', 'cat/Sc', 'dog/Sc', 'house/SDGc', 'boat/Sc', 'happy/U', 'do/UA', 'done/U', 'Paris', 'London', 'NASA/k', 'iPhone/k', 'McDonald/k',
  'caf\195\169/S', 'fa\195\167ade/S', 'teh/b', 'whilst/r', 'color', 'colour', 'play/SDGA', 'player/S', 'a', 'I', 'an', 'in', 'it\'s', 'o\'clock',
  'walk/SDG', 'talk/SDG', ''}, 'en.dic', 'b')
vim.cmd('silent mkspell! spell/en en')
vim.fn.writefile({'/regions=usgb', 'color/1', 'colour/2', 'center/1', 'centre/2', 'shared', 'gray/1', 'grey/2', ''}, 'rg_us', 'b')
vim.fn.writefile({'colour', 'centre', 'grey', 'shared', ''}, 'rg_gb', 'b')
vim.cmd('silent mkspell! spell/rg rg_us rg_gb')
vim.fn.writefile({'theirs', 'badone/!', 'rareone/?', ''}, 'spell/en.utf-8.add', 'b')
vim.cmd('silent mkspell! spell/en.utf-8.add')
vim.o.runtimepath = vim.fn.getcwd(); vim.o.spelllang = 'en'; vim.o.spell = true
vim.fn.writefile({'teh/the', 'bery/berry', 'appel/apple/extra', 'noslash', 'Thier/Their', ''}, 'sugs.txt', 'b')
vim.cmd([=[
func! MySuggest()
  return [[v:val . 'x', 10], ['literal', 5], [toupper(v:val), 30], ['apple', 1], ['zzlast', 9999]]
endfunc
func! BadSuggest()
  return [[v:val . 'x', 10], 'notalist', [1, 2], ['tooshort']]
endfunc
func! NotList()
  return 'text'
endfunc
]=])
local words = {'aple', 'appel', 'apples', 'berys', 'bakeing', 'rebakd', 'foto', 'fotograf', 'stashun', 'nashun', 'karakter', 'teh', 'thier', 'ther',
  'catdog', 'dogcta', 'houseboat', 'housboat', 'unhapy', 'undo', 'undoo', 'paris', 'london', 'nasa', 'Nasa', 'iphone', 'IPHONE', 'mcdonald', 'cafe',
  'facade', 'whlst', 'colr', 'Aple', 'APLE', 'aPle', 'plaing', 'replayd', 'plaier', 'its', 'oclock', 'wlak', 'talkk', 'xyzzyqq', 'thecat', 'inthe',
  'a', 'zz', 'applepie', 'Theirs', 'badone', 'rareon', 'caf\195\168', 'fa\195\167ad', 'walkd talks', 'do ne', 'the the', '', '   ', 'x'}
local methods = {'best', 'fast', 'double', 'best,3', 'fast,1', 'double,2', 'best,timeout:-1', 'best,timeout:0', 'file:sugs.txt', 'expr:MySuggest()',
  'best,file:sugs.txt,expr:MySuggest()', 'file:nosuch.txt,fast', 'expr:NoSuchFunc()', 'expr:BadSuggest()', 'expr:NotList(),fast', 'expr:MySuggest(),4'}
for _, method in ipairs(methods) do
  vim.o.spellsuggest = method
  for _, word in ipairs(words) do
    record(method .. ' ' .. word, function() return {vim.fn.spellsuggest(word), vim.fn.spellsuggest(word, 3), vim.fn.spellsuggest(word, 4, 1)} end)
  end
end
for _, value in ipairs({'', 'x', 'best,fast', 'best,0', 'best,-1', '5', 'best,5,7', 'timeout:5', 'best,timeout:', 'best,timeout:x', 'double,file:,expr:', 'BEST',
  'best,,3', 'fast,99999', 'best,timeout:99'}) do
  record('sps ' .. value, function() vim.cmd('set spellsuggest=' .. value); return {vim.o.spellsuggest, vim.fn.spellsuggest('aple', 2)} end)
end
vim.o.spellsuggest = 'best'
for _, opts in ipairs({'spelllang=rg', 'spelllang=rg_us', 'spelllang=rg_gb', 'spelllang=en,rg_gb', 'spelllang=en spellcapcheck=', 'spelllang=en nospell',
  'spelllang=en spell spelloptions=camel', 'spelllang=en spelloptions= spellcapcheck&'}) do
  record('opts ' .. opts, function()
    vim.cmd('set ' .. opts)
    local out = {}
    for _, word in ipairs({'colr', 'centr', 'gry', 'sharde', 'aple', 'catDgo', 'Colour'}) do out[#out + 1] = vim.fn.spellsuggest(word, 6) end
    return out
  end)
end
-- z= and friends in a buffer.
vim.o.spelllang = 'en'; vim.o.spell = true; vim.o.columns = 80; vim.o.lines = 30
local function buffer_case(label, lines, keys, sps)
  record(label, function()
    vim.cmd('enew!'); vim.fn.setline(1, lines); vim.o.spellsuggest = sps or 'best'
    local out = vim.fn.execute('normal ' .. vim.api.nvim_replace_termcodes(keys, true, true, true), 'silent!')
    local err = vim.v.errmsg; vim.v.errmsg = ''
    return {out, err, vim.fn.getline(1, '$'), vim.fn.getpos('.'), vim.fn.getreg('.')}
  end)
end
buffer_case('z=1', {'the aple is here'}, 'wz=1<CR>')
buffer_case('z=2', {'the aple is here'}, 'wz=2<CR>')
buffer_case('z=0', {'the aple is here'}, 'wz=0<CR>')
buffer_case('z=99', {'the aple is here'}, 'wz=99<CR>')
buffer_case('1z=', {'the aple is here'}, 'w1z=')
buffer_case('3z=', {'the aple is here'}, 'w3z=')
buffer_case('99z=', {'the aple is here'}, 'w99z=')
buffer_case('z= good word', {'the apple is here'}, 'wz=1<CR>')
buffer_case('z= start', {'aple is here'}, '1z=')
buffer_case('z= end', {'here is aple'}, '$1z=')
buffer_case('z= on space', {'the  aple'}, '4|1z=')
buffer_case('z= capital', {'Here. aple is here'}, 'w1z=')
buffer_case('z= sentence start', {'aple. aple is'}, '1z=')
buffer_case('z= no bad word', {'the apple'}, '1z=')
buffer_case('z= empty', {''}, '1z=')
buffer_case('z= visual', {'the ap le is'}, 'wvee1z=')
buffer_case('z= visual multi', {'the ap', 'le is'}, 'wvj1z=')
buffer_case('z= banned', {'say teh word'}, 'w1z=')
buffer_case('z= rare', {'and whilst here'}, 'w1z=')
buffer_case('z= multibyte', {'un caf\195\168 noir'}, 'w1z=')
buffer_case('z= two words', {'the walkd talks'}, 'w1z=')
buffer_case('z= compound', {'a housboat here'}, 'w1z=')
buffer_case('z= repeat', {'aple and aple and aple'}, '1z=:spellrepall<CR>')
buffer_case('spellrepall none', {'aple'}, ':spellrepall<CR>')
buffer_case('z= file', {'say teh word'}, 'w1z=', 'file:sugs.txt')
buffer_case('z= expr', {'say aple word'}, 'w2z=', 'expr:MySuggest()')
buffer_case('z= double', {'say fotograf word'}, 'wz=1<CR>', 'double')
buffer_case('z= limit', {'say aple word'}, 'wz=1<CR>', 'best,2')
buffer_case('z= nomodifiable', {'say aple word'}, ':set nomodifiable<CR>w1z=:set modifiable<CR>')
buffer_case('z= undo', {'say aple word'}, 'w1z=u')
buffer_case('z= dot', {'aple and aple'}, '1z=ww.')
buffer_case('z= verbose', {'say aple word'}, ':set verbose=1<CR>wz=1<CR>:set verbose=0<CR>')
buffer_case('z= verbose fast', {'say aple word'}, ':set verbose=1<CR>wz=2<CR>:set verbose=0<CR>', 'fast')
buffer_case('z= verbose double', {'say fotograf word'}, ':set verbose=1<CR>wz=1<CR>:set verbose=0<CR>', 'double')
buffer_case('z= rightleft', {'say aple word'}, ':set rightleft<CR>wz=1<CR>:set norightleft<CR>')
buffer_case('z= rightleft verbose', {'say aple word'}, ':set rightleft verbose=1<CR>wz=1<CR>:set norightleft verbose=0<CR>')
buffer_case('z= longer', {'the the cat'}, 'z=1<CR>')
buffer_case('z= part', {'say walkd talks now'}, 'wz=3<CR>:spellrepall<CR>')
record('nospell z=', function() vim.o.spell = false; vim.cmd('enew!'); vim.fn.setline(1, 'aple'); return {vim.fn.execute('normal 1z=', 'silent!'), vim.v.errmsg, vim.fn.getline(1), vim.o.spell} end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
