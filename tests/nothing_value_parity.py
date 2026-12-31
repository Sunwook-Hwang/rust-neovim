#!/usr/bin/env python3
"""Nothing under the cursor, an empty text or a null value never ends rvim and acts as in nvim (#218).

C code keeps "no text" as a null pointer. This test gives every value-only Vimscript function null and
empty strings, lists, dicts and blobs, also inside lists and dict entries, and types every key and Ex
command that reads the word, file name, tag or pattern at the cursor where there is none. Functions
that signal, start, delete or connect to anything are not in FUNCTIONS, and must not be added.
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from _editor_env import editor_env, pinned_nvim

FUNCTIONS = """
abs acos add and append appendbufline argc argidx arglistid argv asin atan atan2 blob2list blob2str bufadd bufexists
buflisted bufname bufnr bufwinid bufwinnr byte2line byteidx byteidxcomp ceil changenr char2nr charclass charcol
charidx cindent clearmatches col complete complete_add complete_check complete_info copy cos cosh count ctxget
ctxpop ctxpush ctxset ctxsize cursor deepcopy deletebufline dictwatcheradd dictwatcherdel did_filetype diff_filler
diff_hlID digraph_get digraph_getlist digraph_set digraph_setlist empty escape eventhandler exists exp expand
expandcmd extend extendnew filereadable filewritable filter finddir findfile float2nr floor fmod
fnameescape fnamemodify foldclosed foldclosedend foldlevel foldtext foldtextresult fullcommand funcref
function get getbufinfo getbufline getbufoneline getbufvar getchangelist getcharmod getcharpos getcharsearch
getcmdcomplpat getcmdcompltype getcmdline getcmdpos getcmdprompt getcmdscreenpos getcmdtype getcmdwintype getcurpos
getcursorcharpos getfperm getfsize getftype getjumplist getline getloclist getmarklist getmatches getmousepos getpos
getqflist getreg getreginfo getregion getregionpos getregtype gettabinfo gettabvar gettabwinvar gettagstack gettext
getwininfo getwinpos getwinposx getwinposy getwinvar glob2regpat has has_key haslocaldir hasmapto histadd histdel
histget histnr hlID hlexists iconv indent index indexof insert invert isabsolutepath isdirectory isinf islocked
isnan items join json_decode json_encode keys keytrans len line line2byte lispindent list2blob list2str log log10
map maparg mapcheck maplist mapnew mapset match matchadd matchaddpos matcharg matchbufline matchdelete matchend
matchfuzzy matchfuzzypos matchlist matchstr matchstrlist matchstrpos max menu_get menu_info min mode msgpackdump
msgpackparse nextnonblank nr2char or pathshorten pow prevnonblank printf prompt_getinput prompt_getprompt pum_getpos
pumvisible range readblob readfile reduce reg_executing reg_recorded reg_recording reltimestr remove repeat reverse
round screenattr screenchar screenchars screencol screenpos screenrow screenstring search searchcount searchdecl
searchpair searchpairpos searchpos setbufline setbufvar setcellwidths setcharpos setcharsearch setcmdline setcmdpos
setcursorcharpos setenv setline setloclist setmatches setpos setqflist setreg settabvar settabwinvar settagstack
setwinvar shellescape shiftwidth sign_define sign_getdefined sign_getplaced sign_jump sign_place sign_placelist
sign_undefine sign_unplace sign_unplacelist simplify sin sinh slice sort soundfold spellbadword spellsuggest split
sqrt state str2blob str2float str2list str2nr strcharlen strcharpart strchars strdisplaywidth strgetchar stridx
string strlen strpart strptime strridx strtrans strutf16len strwidth submatch substitute swapinfo swapname synID
synIDattr synIDtrans synconcealed synstack tabpagebuflist tabpagenr tabpagewinnr tagfiles taglist tan tanh tolower
toupper tr trim trunc type uniq utf16idx values virtcol virtcol2col visualmode wildmenumode wildtrigger
win_findbuf win_getid win_gettype win_gotoid win_id2tabwin win_id2win win_line win_move_separator
win_move_statusline win_screenpos win_splitmove winbufnr wincol windowsversion winheight winlayout winline winnr
winrestcmd winrestview winsaveview winwidth wordcount xor
""".split()
LUA = r"""
local api, fn = vim.api, vim.fn
local work = vim.json.decode(table.concat(fn.readfile(vim.env.WORK), '\n'))
local out = io.open(vim.env.OUT, 'w')
local function log(text)
  out:write((text:gsub('\n', '~')), '\n')
  out:flush()
end
local function eval(expression)
  log('>' .. expression)
  vim.v.errmsg = ''
  local ok, value = pcall(api.nvim_eval, 'string(' .. expression .. ')')
  log((ok and value or value:gsub('^.-Vim', 'Vim')):sub(1, 300) .. ' | ' .. vim.v.errmsg)
end
local plain = { "''", 'v:_null_string', '[]', 'v:_null_list', '{}', 'v:_null_dict', 'v:_null_blob', '0', "'x'",
  '[v:_null_string]', '[v:_null_list]', '[v:_null_dict]', "{'x': v:_null_string}" }
local entries = { "{'%s': v:_null_string}", "{'%s': v:_null_list}", "{'%s': v:_null_dict}" }
for _, name in ipairs(work.functions) do
  for _, first in ipairs(plain) do
    eval(name .. '(' .. first .. ')')
    for _, second in ipairs(plain) do eval(name .. '(' .. first .. ', ' .. second .. ')') end
  end
end
for _, case in ipairs(work.dicts) do
  for _, key in ipairs(case[2]) do
    for _, entry in ipairs(entries) do eval((case[1]:gsub('@', (entry:format(key):gsub('%%', '%%%%'))))) end
  end
end
for _, expression in ipairs(work.expressions) do eval(expression) end
for _, options in ipairs(work.options) do
  for _, text in ipairs(work.texts) do
    for _, keys in ipairs(work.keys) do
      vim.cmd('silent! tabonly! | silent! only! | silent! %bwipeout! | set all& | set noswapfile')
      if options ~= '' then vim.cmd('silent! set ' .. options) end
      api.nvim_buf_set_lines(0, 0, -1, true, text[1])
      api.nvim_win_set_cursor(0, text[2])
      vim.bo.modified, vim.v.errmsg = false, ''
      log('>' .. options .. vim.inspect(text[1], { newline = '', indent = '' }) .. ' ' .. keys)
      local ok, err = pcall(api.nvim_feedkeys, vim.keycode(keys), 'tx', false)
      log(vim.inspect({ ok, err, fn.mode(1), vim.v.errmsg, api.nvim_buf_get_lines(0, 0, 9, false), fn.getcurpos(),
        fn.winnr('$'), fn.getreg('"'), fn.getreg('/') }, { newline = '', indent = '' }))
    end
  end
end
log('DONE')
out:close()
vim.cmd('qa!')
"""
DICTS = [
    ["setqflist([@])", ["filename", "module", "text", "pattern", "type", "user_data", "nr", "lnum"]],
    ["setqflist([], ' ', @)", ["title", "items", "lines", "efm", "context", "id"]],
    ["getqflist(@)", ["title", "items", "lines", "efm", "context", "id"]],
    ["setmatches([@])", ["group", "pattern", "priority", "id", "pos1"]],
    ["settagstack(1, @)", ["items", "curidx"]],
    ["settagstack(1, {'items': [@]})", ["tagname", "from", "bufnr"]],
    ["setreg('a', @)", ["regcontents", "regtype", "isunnamed"]],
    ["sign_define('s', @)", ["icon", "text", "linehl", "texthl", "numhl"]],
    ["sign_placelist([@])", ["name", "group", "buffer", "lnum", "id"]],
    ["mapset('n', 0, @)", ["lhs", "rhs", "lhsraw", "desc", "callback"]],
    ["mapset(@)", ["mode", "abbr", "lhs"]],
    ["setcharsearch(@)", ["char", "forward", "until"]],
    ["searchcount(@)", ["pattern", "pos", "maxcount", "recompute"]],
    ["matchfuzzy(['x', v:_null_string, v:_null_dict], 'x', @)", ["key", "limit", "matchseq"]],
    ["matchfuzzypos([v:_null_dict, v:_null_list], 'x', @)", ["key", "limit"]],
    ["getregion([0, 1, 1, 0], [0, 1, 1, 0], @)", ["type", "exclusive"]],
    ["winrestview(@)", ["lnum", "col", "topline"]],
    ["getbufinfo(@)", ["buflisted", "bufloaded"]],
]
EXPRESSIONS = """\
getcompletion('x', v:_null_string)
win_getid('', [])
win_getid(1, [])
get(v:_null_list, [])
get(v:_null_list, 0, 'none')
get(v:_null_dict, [], 'none')
get(v:_null_blob, 0, 'none')
assert_equal(v:_null_dict, {'x': v:_null_dict})
complete(1, [v:_null_string, v:_null_dict])
map(v:_null_list, 'v:val')
sort([v:_null_string, v:_null_string])
v:_null_string . v:_null_string
luaeval('tostring(select(2, pcall(vim._ts_inspect_language, "a\\0b")))')
v:_null_string =~ v:_null_string
'x' =~ v:_null_string
substitute('x', v:_null_string, v:_null_string, v:_null_string)
v:_null_string[0]
v:_null_string[0:1]
v:_null_string->split()
extend(v:_null_dict, v:_null_dict)
nvim_strwidth(v:_null_string)
nvim_replace_termcodes(v:_null_string, v:true, v:true, v:true)
nvim_buf_set_text(0, 0, 0, 0, 0, [v:_null_string])
nvim_buf_set_name(0, v:_null_string)
nvim_put([v:_null_string], v:_null_string, v:true, v:true)
nvim_parse_cmd(v:_null_string, {})
nvim_parse_expression(v:_null_string, v:_null_string, v:true)
nvim_echo([[v:_null_string, v:_null_string]], v:true, {})
nvim_eval_statusline(v:_null_string, {'highlights': v:true})
nvim_buf_set_extmark(0, nvim_create_namespace(v:_null_string), 0, 0, {'virt_text': [[v:_null_string, v:_null_string]], 'virt_lines': [[]]})
nvim_set_keymap('n', v:_null_string, v:_null_string, {'desc': v:_null_string})
nvim_create_user_command(v:_null_string, v:_null_string, {})
nvim_set_option_value(v:_null_string, v:_null_string, {})
nvim_get_hl(0, {'name': v:_null_string})
nvim_exec_autocmds(v:_null_string, {'pattern': v:_null_string})
nvim_cmd({'cmd': v:_null_string}, {})
nvim_cmd({'cmd': 'echo', 'args': [v:_null_string]}, {})""".splitlines()
# nvim 0.12.6 itself ends here; rvim must return what it returns for the empty value.
RVIM_ONLY = {
    "getcompletiontype(v:_null_string)": "'command' | ",
    "getcompletion(v:_null_string, 'cmdline') == getcompletion('', 'cmdline')": "1 | ",
    "matchfuzzy([v:_null_dict], 'x', {'text_cb': {d -> 'x'}})": "[{}] | ",
    "flatten([v:_null_list, [1, v:_null_list]])": "[1] | ",
    "flattennew([v:_null_list, [1, v:_null_list]])": "[1] | ",
    "setqflist([], ' ', {'quickfixtextfunc': v:_null_list})": "Vim:E921: Invalid callback argument | ",
}
OPTIONS = ["", r"define=^\s*#\s*define include=^\s*#\s*include tags=./none keywordprg=:help", "define= include= includeexpr= path= tags= dictionary= thesaurus= complete= completeopt= keywordprg= grepprg= makeprg= errorformat= grepformat= shell= spellfile= spelllang= suffixesadd= isfname= iskeyword= matchpairs= comments= commentstring= cinkeys= cinwords= nrformats= cpoptions= virtualedit= selection= backspace= whichwrap= formatlistpat= paragraphs= sections= breakat= listchars= fillchars= statusline= tagfunc= omnifunc= completefunc= thesaurusfunc= operatorfunc= quoteescape= lispwords= foldmarker= indentkeys= wildmode= wildchar= helplang= cdpath= fileignorecase= history= display= mousescroll= rulerformat= titlestring= tabline= winbar= statuscolumn= colorcolumn= signcolumn= equalprg= formatprg= formatexpr= indentexpr= syntax= filetype= patchmode= backupext= shortmess= mouse= belloff="]
TEXTS = [[[""], [1, 0]], [["one two", "", "#define X 1"], [2, 0]], [["one ", "  x"], [1, 3]]]
KEYS = """
gf gF gF K * # g* g# [i ]i [I ]I [d ]d [D ]D [<Tab> ]<Tab> <C-]> g] g<C-]> <C-W>i <C-W>d <C-W>f <C-W>F <C-W>gf
<C-W>gF <C-W>] <C-W>} <C-W>g} <C-W>g] <C-W><C-I> <C-W><C-D> gd gD 1gD % g% [( ]) [{ ]} [[ ]] [] ][ [m ]m [* ]* [# ]#
[c ]c [s ]s [S z= 1z= zg zw zug zG zuw ga g8 gqq gww == g?? guu gUU g~~ dd D x X p P gp ]p [p J gJ ~ >> << <C-A>
<C-X> 5<C-A> rx r<CR> R<Esc> s<Esc> S<Esc> C<Esc> cc<Esc> & g& @a @@ @: @" . u <C-R> U yy Y y$ yiw ; , n N gn gN gv
gi<Esc> g; g, `` '' `a 'a '. `[ `] '< `> <C-O> <C-I> <C-T> zf zF zd zD zE zo zc za zj zk gt gT ge gE b w e B W E { }
( ) H L M ^ $ 0 _ - + g_ gm gM go gI<Esc> gO g<lt> q:<CR> q/<CR> q?<CR> qaq && diw daw diW daW dis das dip dap di(
da( di{ da{ di[ da[ di<lt> da<lt> dit dat di" da" di' da' di` da` yiw yaw yiW yaW yis yas yip yap yi( ya( yi{ ya{
yi[ ya[ yi<lt> ya<lt> yit yat yi" ya" yi' ya' yi` ya` viw vaw viW vaW vis vas vip vap vi( va( vi{ va{ vi[ va[ vi<lt>
va<lt> vit vat vi" va" vi' va' vi` va` guiw guaw guiW guaW guis guas guip guap gui( gua( gui{ gua{ gui[ gua[ gui<lt>
gua<lt> guit guat gui" gua" gui' gua' gui` gua` vgf v* v# vp vP vJ vu vU v~ v<C-A> vg<C-A> v<C-]> vo vO v$y vgn
v= v<lt> vgq vz= vzg va" vy vd vc<Esc> v:<CR> Vp VJ Vu V= Vgq Vc<Esc> V:<CR> <C-V>$Ax<Esc> <C-V>Ix<Esc> <C-V>p
<C-V>$y <C-V>c<Esc> <C-V>o <C-V>O i<C-X><C-L> i<C-X><C-F> i<C-X><C-]> i<C-X><C-I> i<C-X><C-D> i<C-X><C-V>
i<C-X><C-Q> i<C-X><C-U> i<C-X><C-O> i<C-X><C-S> i<C-X><C-N> i<C-X><C-P> i<C-X><C-E> i<C-X><C-Y> i<C-X><C-Z>
i<C-X><C-X> i<C-X><C-R> i<C-X>s a<C-X><C-D><C-N> a<C-X><C-I><C-P> a<C-X><C-V><C-N> a<C-X><C-L><C-Y> a<C-X><C-F><C-E>
i<C-N> i<C-P> i<C-E> i<C-Y> i<C-A> i<C-@> i<C-W> i<C-U> i<C-T> i<C-D> i<C-K>a: i<C-V>065 i<C-V>u00e9 i<C-R>a i<C-R>"
i<C-R>/ i<C-R>: i<C-R>. i<C-R>% i<C-R># i<C-R>- i<C-R>=<CR> i<C-R>_ i<C-R><C-R>a i<C-R><C-O>a i<C-R><C-P>" i<C-G>u
i<C-G>j i<C-]> i<BS> i<Del> i<C-O>gf i<C-O>* i<Tab> i<C-N><C-N> i<C-P><C-E> :<C-R><C-W><C-C> :<C-R><C-A><C-C>
:<C-R><C-F><C-C> :<C-R><C-L><C-C> :<C-R><C-O><C-C> :<C-R>a<C-C> :<C-R>/<C-C> :<C-R>:<C-C> :<C-R>%<C-C> :<C-R>#<C-C>
:<C-R>=<CR> :<C-A><C-C> :<C-F><CR> :<Up><C-C> :<C-P><C-C> :<C-W><C-C> :<C-U><C-C> :<C-K>a:<C-C> :<C-\\>e""<CR>
:<C-\\>e"x"<CR> /<C-R><C-W><C-C> /<C-L><C-C> /<C-G><C-C> /<C-T><C-C> /<CR> ?<CR> /<C-R>/<CR> //e<CR> //;//<CR>
""".split() + """\
:b <Tab><C-C>
:tag <Tab><C-C>
:set <Tab><C-E><C-C>
:let <Tab><C-C>
:call <Tab><C-C>
:ptag<CR>
:tag<CR>
:tselect<CR>
:tjump<CR>
:ptjump<CR>
:ptselect<CR>
:stag<CR>
:stjump<CR>
:stselect<CR>
:tags<CR>
:tnext<CR>
:tprevious<CR>
:ptnext<CR>
:pop<CR>
:isearch<CR>
:isearch //<CR>
:isearch! //<CR>
:ilist<CR>
:ilist //<CR>
:ijump<CR>
:ijump //<CR>
:isplit<CR>
:isplit //<CR>
:dsearch<CR>
:dsearch //<CR>
:dlist<CR>
:dlist //<CR>
:djump<CR>
:djump //<CR>
:dsplit<CR>
:dsplit //<CR>
:checkpath<CR>
:checkpath!<CR>
:psearch<CR>
:psearch //<CR>
:find<CR>
:sfind<CR>
:tabfind<CR>
:cfile<CR>
:cbuffer<CR>
:cgetbuffer<CR>
:cexpr ""<CR>
:cexpr []<CR>
:cexpr [""]<CR>
:lexpr ""<CR>
:caddexpr ""<CR>
:cgetexpr v:_null_string<CR>
:cexpr v:_null_list<CR>
:cfirst<CR>
:clist<CR>
:cnext<CR>
:cc<CR>
:cwindow<CR>
:vimgrep // %<CR>
:vimgrep /x/ %<CR>
:vimgrep<CR>
:lvimgrep // %<CR>
:spellgood<CR>
:spellwrong<CR>
:spellundo<CR>
:spellrare<CR>
:spellrepall<CR>
:match<CR>
:match //<CR>
:match Error //<CR>
:s//<CR>
:s//x/<CR>
:s/x//<CR>
:s///<CR>
:&<CR>
:&&<CR>
:~<CR>
:g//<CR>
:g//p<CR>
:v//p<CR>
:g/x/<CR>
:normal<CR>
:normal!<CR>
:abbreviate<CR>
:unabbreviate<CR>
:iabbrev<CR>
:unmap<CR>
:unmenu<CR>
:emenu<CR>
:popup<CR>
:sign<CR>
:sign define<CR>
:sign place<CR>
:sign unplace<CR>
:sign list<CR>
:registers<CR>
:registers a<CR>
:display<CR>
:marks<CR>
:marks a<CR>
:delmarks<CR>
:delmarks!<CR>
:jumps<CR>
:changes<CR>
:digraphs<CR>
:digraphs a<CR>
:echo<CR>
:echomsg ""<CR>
:echomsg v:_null_string<CR>
:echoerr ""<CR>
:echohl<CR>
:execute<CR>
:execute ""<CR>
:execute v:_null_string<CR>
:@a<CR>
:@@<CR>
:@:<CR>
:*<CR>
:doautocmd<CR>
:doautoall<CR>
:augroup<CR>
:delcommand<CR>
:delfunction<CR>
:let x<CR>
:unlet<CR>
:const<CR>
:lockvar<CR>
:unlockvar<CR>
:filter<CR>
:filter // ls<CR>
:filter // messages<CR>
:sort<CR>
:sort //<CR>
:sort /x/<CR>
:uniq<CR>
:ls<CR>
:files<CR>
:bdelete<CR>
:bnext<CR>
:args<CR>
:argadd<CR>
:argdelete<CR>
:argedit<CR>
:argument<CR>
:next<CR>
:diffget<CR>
:diffput<CR>
:diffthis<CR>
:diffupdate<CR>
:diffpatch<CR>
:diffsplit<CR>
:syntax<CR>
:syntax list<CR>
:syntax keyword<CR>
:syntax match<CR>
:syntax region<CR>
:syntax cluster<CR>
:syntax sync<CR>
:syntax sync match<CR>
:ownsyntax<CR>
:setfiletype<CR>
:retab<CR>
:retab 0<CR>
:left<CR>
:right<CR>
:center<CR>
:move<CR>
:copy<CR>
:join<CR>
:put a<CR>
:put =""<CR>
:put =v:_null_string<CR>
:put =v:_null_list<CR>
:0put =[]<CR>
:delete<CR>
:yank<CR>
:k<CR>
:mark<CR>
:ka<CR>
:=<CR>
:#<CR>
:print<CR>
:list<CR>
:number<CR>
:z<CR>
:z=<CR>
:pwd<CR>
:tabs<CR>
:tabnew #<CR>
:tabmove<CR>
:tabdo<CR>
:windo<CR>
:bufdo<CR>
:argdo<CR>
:cfdo<CR>
:ldo<CR>
:wincmd<CR>
:wincmd f<CR>
:wincmd ]<CR>
:wincmd i<CR>
:wincmd d<CR>
:wincmd g<CR>
:pedit<CR>
:pedit #<CR>
:ball<CR>
:sball<CR>
:all<CR>
:scriptencoding<CR>
:breakadd<CR>
:breaklist<CR>
:breakdel<CR>
:redraw<CR>
:set define?<CR>
:set path=<CR>
:lua<CR>
:lua =<CR>
:lua =nil<CR>
:luado<CR>
:luado return<CR>
:luafile<CR>
:=<CR>
:cabbrev<CR>
:cmap<CR>
:lmap<CR>
:view<CR>
:new<CR>
:vnew<CR>
:enew<CR>
:wundo<CR>
:rundo<CR>
:fold<CR>
:foldopen<CR>
:foldclose<CR>
:folddoopen<CR>
:folddoclosed<CR>
:stopinsert<CR>
:snext<CR>
:rewind<CR>
:last<CR>
:try<CR>
:endtry<CR>
:catch<CR>
:throw<CR>
:throw ""<CR>
:throw v:_null_string<CR>
:finish<CR>
:return<CR>
:call<CR>
:eval<CR>
:eval ""<CR>
:for<CR>
:endfor<CR>
:while<CR>
:if<CR>
:endif<CR>
:else<CR>
:swapname<CR>
:noswapfile<CR>
:keeppatterns<CR>
:keepjumps<CR>
:lockmarks<CR>
:silent<CR>
:silent!<CR>
:verbose<CR>
:verbose 1<CR>
:vertical<CR>
:topleft<CR>
:tab<CR>
:hide<CR>
:confirm<CR>
:noautocmd<CR>
:leftabove<CR>
:horizontal<CR>
:dl<CR>
:dp<CR>
:2match<CR>
:3match<CR>
:2match //<CR>
:nohlsearch<CR>
:smile<CR>
:goto<CR>
:goto 0<CR>
:caddbuffer<CR>
:cbottom<CR>
:colder<CR>
:chistory<CR>
:cclose<CR>
:copen<CR>
:ltag<CR>
:ltag x<CR>
:tlmenu<CR>
:winsize<CR>
:resize<CR>
:const x<CR>
:echon<CR>
:echon ""<CR>
:let @a=""<CR>
:let @/=""<CR>
:let @a=v:_null_string<CR>
:let @/=v:_null_string<CR>
:let &path=v:_null_string<CR>
:let &sel=v:_null_string<CR>
:let x=v:_null_string.v:_null_string<CR>
:tag <lt>cword><CR>
:echo "" =~ ""<CR>
:echo v:_null_string =~ v:_null_string<CR>
:echo "x" =~ v:_null_string<CR>
:echo [] == v:_null_list<CR>
:echo {} == v:_null_dict<CR>
:echo v:_null_blob == 0z<CR>
:for x in v:_null_list |<CR>
: endfor<CR>
:for x in v:_null_string |<CR>
: endfor<CR>
:let [a] = v:_null_list<CR>
:let [a;b] = v:_null_list<CR>
:let x = v:_null_dict |<CR>
: let x.a = 1<CR>
:let x = v:_null_list |<CR>
: let x[0] = 1<CR>
:let x = v:_null_list |<CR>
: let x += [1]<CR>
:let x = v:_null_dict |<CR>
: unlet x.a<CR>
:echo expand("<lt>cword>")<CR>
:echo expand("<lt>cWORD>")<CR>
:echo expand("<lt>cfile>")<CR>
:echo expand("<lt>cexpr>")<CR>
:echo expand("<lt>afile>")<CR>
:echo expand("<lt>abuf>")<CR>
:echo expand("<lt>amatch>")<CR>
:echo expand("%")<CR>
:echo expand("#")<CR>
:echo expand("%:p:h")<CR>
:echo expand("%:t")<CR>
:echo expand("%:e")<CR>
:echo expand("%:s///")<CR>
:echo expand("%:gs///")<CR>
:echo expand("##")<CR>""".splitlines()
BATCHES = 3


def run(binary: Path, home: Path, work: dict) -> list[str]:
    home.mkdir()
    script, out, todo = home / "case.lua", home / "out", home / "work"
    script.write_text(LUA, encoding="utf-8")
    todo.write_text(json.dumps(work), encoding="utf-8")
    process = subprocess.run(
        [binary, "--headless", "--clean", "-n", "-i", "NONE", "-S", script],
        # With NVIM_TEST an error shown before the mode waits for 0.1 s, not for seconds.
        env=editor_env(binary, home, OUT=str(out), WORK=str(todo), NVIM_TEST="1"),
        cwd=home,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        timeout=240,
    )
    lines = out.read_text(encoding="utf-8", errors="replace").replace(str(home), "HOME").splitlines()
    return lines if lines[-1:] == ["DONE"] else [*lines, f"rvim ended with status {process.returncode}"]


def main() -> None:
    binary, bad, cases = Path(sys.argv[1]).resolve(), [], 0
    nothing = {"functions": [], "dicts": [], "expressions": [], "options": [], "texts": TEXTS, "keys": KEYS}
    works = [nothing | {"functions": FUNCTIONS[start::BATCHES]} for start in range(BATCHES)]
    works += [nothing | {"options": [options]} for options in OPTIONS]
    works.append(nothing | {"dicts": DICTS, "expressions": EXPRESSIONS})
    with tempfile.TemporaryDirectory() as scratch, ThreadPoolExecutor(3) as pool:
        base = Path(scratch).resolve()
        ours = [pool.submit(run, binary, base / f"rvim{n}", work) for n, work in enumerate(works)]
        only = pool.submit(run, binary, base / "only", nothing | {"expressions": list(RVIM_ONLY)})
        theirs = [pool.submit(run, Path(pinned_nvim()), base / f"nvim{n}", work) for n, work in enumerate(works)]
        for work, got, want in zip(works, ours, theirs):
            got, want = got.result(), want.result()
            assert want[-1] == "DONE", want[-2:]
            # The first text CTRL-X CTRL-V completes at nothing is ":!", so the keys were typed.
            assert not work["options"] or any('{ "!" }' in line for line in want)
            cases += len(want) // 2
            if got[-1] != "DONE":
                bad.append(f"{got[-1]} after {got[-2]}")
            bad += [f"{want[n - 1]}\n  rvim {g}\n  nvim {w}" for n, (g, w) in enumerate(zip(got, want)) if g != w]
        want = [line for expression, value in RVIM_ONLY.items() for line in (f">{expression}", value)] + ["DONE"]
        if only.result() != want:
            bad.append(f"rvim {only.result()}\nwant {want}")
    print("\n".join(bad[:12]))
    if bad:
        raise SystemExit(f"FAIL: {len(bad)} differences in {cases} cases")
    print(f"PASS: {cases} cases without a value equal nvim's")


if __name__ == "__main__":
    main()
