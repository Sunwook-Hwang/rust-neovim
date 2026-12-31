-- C indenting: gg=G, cindent(), typed keys with 'cinkeys', many 'cinoptions'.
local report = {}
local function hex(s) return (s:gsub('.', function(c) return ('%02x'):format(c:byte()) end)) end
local function record(label, fn)
  local ok, value = pcall(fn)
  report[#report + 1] = {label, hex(vim.inspect({ok, value}))}
end
local src = [=[
/* block comment
 * continued
   odd */
#include <stdio.h>
#define MACRO(a, b) \
do { \
x = a; \
} while (0)
// line comment
static int
func(int a,
char *b)
{
int x = 1, y = 2,
z = 3;
char *s = "str \" { ( /* not */ // no";
char c = '{', d = '\'';
const char *raw = R"delim(raw { ( " )delim";
if (a)
x++;
else if (b &&
c)
{
y++;
}
else
z++;
for (int i = 0; i < 10;
i++) {
while (x)
do
y--;
while (y > 0);
}
switch (a) {
case 1:
x = 1;
break;
case 2: {
y = 2;
}
default:
z = call(a, b,
c, nested(d,
e));
}
label:
goto label;
struct S s = {
.a = 1,
.b = { 1, 2,
3 },
};
int arr[] =
{
1, 2,
};
x = a ? b
: c;
x = a +
b *
(c -
d);
return (a
+ b);
}

class Foo : public Bar,
private Baz
{
public:
Foo() : a(1),
b(2)
{
}
protected:
int a;
private:
template <typename T>
void f();
};
namespace ns {
namespace inner
{
void g() { h(); }
}
}
extern "C" {
void k(void);
}
enum E {
A,
B = 2,
};
typedef struct {
int a;
} T;
void K_and_R(a, b)
int a;
char b;
{
if (a) {
} else {
}
}
auto lambda = [](int x) {
return x;
};
var obj = {
key: function() {
return 1;
},
other: [
1,
2
],
};
@Override
public void java() {
synchronized (this) {
}
try {
} catch (Exception e) {
} finally {
}
}
#if defined(X)
# define Y
#else
int z;
#endif
void unclosed(
int a
]=]
local lines = vim.split(src, '\n')
local function fresh(opts)
  vim.cmd('silent! %bwipeout!'); vim.cmd('enew')
  vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
  vim.bo.cindent = true; vim.bo.shiftwidth = 4; vim.bo.tabstop = 8; vim.bo.expandtab = false
  for k, v in pairs(opts or {}) do vim.bo[k] = v end
end
local function all_indents()
  local out = {}
  for l = 1, vim.fn.line('$') do out[l] = vim.fn.indent(l) end
  return table.concat(out, ' ')
end
local cinos = {'', '>2', 'e2', 'n2', 'f2', '{2', '}2', '^2', 'L0', 'L2', ':0', ':2', '=2', 'l1', 'b1', 'g0', 'g2', 'h2', 'N-s', 'E-s', 'ps', 't0', 'ts', 'i2', '+2', 'c0', 'C1', '/2',
               '(0', '(4', 'us', 'U1', 'w1', 'W4', 'k4', 'm1', 'M1', 'j1', 'J1', ')20', '*30', '#1', 'P1', '(0,W4', '(0,w1,m1', 'j1,J1,(0', '>s,e0,n0,f0,{0,}0,^0,:s,=s,l0,b0,gs,hs,ps,ts,is,+s,c3,C0,/0,(2s,us,U0,w0,W0,m0,j0,)20,*30',
               '{1s,>2s,e-1s,^-1s,n-1s', ':0,g0,t0,(0,W2s', 'f1s,{s', '>.5s', '(s,U1,m1', '+0,(0,u0', 'N-s,g0,h0,i0', 'b1,=0,l1', 'k2s,(s', 'J1,j1,+2', '(1s,W1s,k1s,m1,ws', '>-2', 'x', '>,', 's', '(0,M1,m1'}
for _, cino in ipairs(cinos) do
  record('cino=' .. cino .. ' =G', function()
    fresh(); vim.bo.cinoptions = cino
    vim.cmd('silent! normal! gg=G')
    return all_indents()
  end)
  record('cino=' .. cino .. ' cindent()', function()
    fresh(); vim.bo.cinoptions = cino
    local out = {}
    for l = 0, vim.fn.line('$') + 1 do out[#out + 1] = vim.fn.cindent(l) end
    return table.concat(out, ' ')
  end)
end
for _, o in ipairs({{shiftwidth = 2}, {shiftwidth = 0, tabstop = 3}, {expandtab = true, shiftwidth = 3}, {cinwords = 'if,else,while,do,for,switch,foo'}, {cinwords = ''},
                    {cinscopedecls = 'public,signals,slots'}, {comments = 's1:/*,mb:*,ex:*/,://'}, {comments = ''}, {lisp = true}, {indentexpr = '5'}, {smartindent = true}}) do
  record('opt ' .. vim.inspect(o):gsub('\n', ' ') .. ' =G', function()
    fresh(o); vim.cmd('silent! normal! gg=G'); return all_indents()
  end)
end
record('filetype-ish java', function() fresh(); vim.bo.cinoptions = 'j1'; vim.cmd('silent! normal! gg=G'); return vim.api.nvim_buf_get_lines(0, 0, -1, false) end)
-- Typing with 'cinkeys'.
local typed = {'if (x) {<CR>y;<CR>}<CR>else<CR>z;<CR>', 'switch (a) {<CR>case 1:<CR>x;<CR>break;<CR>default:<CR>y;<CR>}', 'int f()<CR>{<CR>label:<CR>x;<CR>#ifdef A<CR>y;<CR>#endif<CR>}',
               'class A {<CR>public:<CR>int x;<CR>private:<CR>};', 'f(a,<CR>b,<CR>c);<CR>x = {<CR>1,<CR>};', '/*<CR>comment<CR>/<CR>x;<CR>// c<CR>y', 'if (a)<CR>b;<CR>else if (c)<CR>d;<CR>while (e)<CR>f;<CR>g;',
               'x<C-f>', '    y<Esc>O{<Esc>o}<Esc>', 'do<CR>x;<CR>while (y);<CR>z;', 'a = b ?<CR>c :<CR>d;', 'namespace n {<CR>void f() {<CR>}<CR>}', 'else<Esc>ccelse', '  :<Esc>a:', 'x()<CR>{<CR>return<CR>1;<CR>}'}
for _, ck in ipairs({'0{,0},0),0],:,0#,!^F,o,O,e', '0{,0},:,0#,!^F,o,O,e,*<Return>,=end,0=foo,<:>,^F', '', '!<C-f>,o', '0#,:,<>>,<<>,*{'}) do
  for i, k in ipairs(typed) do
    record(('cinkeys=%s #%d'):format(ck, i), function()
      vim.cmd('silent! %bwipeout!'); vim.cmd('enew'); vim.bo.cindent = true; vim.bo.shiftwidth = 4; vim.bo.cinkeys = ck
      vim.v.errmsg = ''
      pcall(vim.cmd, 'silent! normal i' .. vim.api.nvim_replace_termcodes(k, true, true, true))
      return {vim.api.nvim_buf_get_lines(0, 0, -1, false), vim.fn.getpos('.'), vim.v.errmsg}
    end)
  end
end
-- Operators on parts, and with indentkeys/expr indent.
for i, k in ipairs({'10G=ap', '20G==', '30G5==', 'gg=%', '60G=i{', '35GVjj=', '13G>i{', '25Go<Esc>', '25GO<Esc>', '40Gcc', '5G=3j', 'G=gg', '14GJ==', '50Gddk==', '22G>>==', '45G<<..=='}) do
  record('op #' .. i .. ' ' .. k, function()
    fresh(); vim.cmd('silent! normal! gg=G')
    pcall(vim.cmd, 'silent! normal ' .. vim.api.nvim_replace_termcodes(k, true, true, true))
    return {all_indents(), vim.fn.getpos('.')}
  end)
end
record('indentkeys expr', function()
  vim.cmd('silent! %bwipeout!'); vim.cmd('enew'); vim.bo.indentexpr = 'len(getline(v:lnum - 1)) % 5'; vim.bo.indentkeys = '0{,0},=end,o,O,!^F,:'
  pcall(vim.cmd, 'silent! normal iabc\rdefgh\rend\r{\rx:\ry' .. vim.api.nvim_replace_termcodes('<C-f>', true, true, true))
  return vim.api.nvim_buf_get_lines(0, 0, -1, false)
end)
vim.fn.writefile({vim.json.encode(report)}, vim.env.REOVIM_REPORT)
vim.cmd('qa!')
