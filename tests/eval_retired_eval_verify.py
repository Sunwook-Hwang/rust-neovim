"""Verify retirement of eval.c under REOVIM_RUST_CORE.

(a) The C object is absent from build/reovim and present in build/baseline.
(b) A C driver built from the ON-build prologue of eval.c and linked against libreovim_core.a
    checks every field of the fifteen Rust-exported host tables against the retired C
    initializers (offsets/enums/sizes against their C expressions, pointers against
    `&symbol`), the initial state of the file-scope statics they point at, and the behaviour
    of every ported `static` callback. The C functions those callbacks call are defined by
    the driver and record their arguments, so the messages, indices and flags are compared
    with what the C one-liners passed. A few entry points are called to show they reach the
    same Rust kernels.
(c) Every non-static function and global the ON build of eval.c defined, and every host
    table, is defined by libreovim_core.a.
Batch 16 removed the bridge headers only eval.c included (`DEAD_HEADERS`) and the host
fields only the Rust kernels used: the message, iteration and lifecycle callbacks
(`iteration.rs` / `message.rs` call their targets directly), the never-called
`initialize_variables` and the EXITFREE cleanup table. The driver declares those four
tables' remaining layouts itself (`HOST_TYPES`); the ported message callbacks are no longer
reachable through a field.
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
sys.path.insert(0, str(Path(__file__).resolve().parent))
from api_retired_link import link, nm_tool  # noqa: E402
from api_vim_native import vim_functions  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NVIM = ROOT/'upstream/neovim/src/nvim'
ARCHIVE = ROOT/'build/reovim/rust/release/libreovim_core.a'
OUT = ROOT/'build/eval-retired-eval'
FILE = 'eval.c'
EXPORTS = '''add_timer_info add_timer_info_all buf_byteidx_to_charidx buf_charidx_to_byteidx
call_func_retlist call_func_retstr call_vim_function callback_call callback_from_typval
char_from_string check_luafunc_name clear_evalarg clear_lval common_job_callbacks
do_string_sub eval0 eval1 eval_call_provider eval_clear eval_expr eval_expr_ext
eval_expr_to_bool eval_expr_typval eval_expr_valid_arg eval_fmt_source_name_line
eval_foldexpr eval_foldtext eval_for_line eval_has_provider eval_init eval_interp_string
eval_isdictc eval_isnamec eval_isnamec1 eval_option eval_to_bool eval_to_number eval_to_string
eval_to_string_eap eval_to_string_safe eval_to_string_skip ex_echo ex_echohl ex_execute f_slice
f_system f_systemlist fill_evalarg_from_eap find_job find_name_end find_option_var_end
find_timer_by_nr free_for_info func_equal garbage_collect get_callback_depth get_copyID
get_echo_hl_id get_env_len get_id_len get_lval get_name_len get_v_event grow_string_tv
handle_subscript invoke_prompt_interrupt is_luafunc last_set_msg list2fpos may_call_simple_func
next_for_item num_divide num_modulus partial_name partial_unref pattern_match prompt_get_input
prompt_invoke_callback restore_v_event save_tv_as_string script_host_eval set_argv_var
set_context_for_expression set_ref_in_callback set_ref_in_ht set_ref_in_item
set_ref_in_list_items set_selfdict set_var_lval skip_expr skip_luafunc_name string2float
string_slice timer_due_cb timer_start timer_stop timer_stop_all timer_teardown tv_to_argv
typval_compare typval_tostring var2fpos var_flavour var_item_copy var_set_global'''.split()
# eval_clear is `#ifdef EXITFREE`; the release build has no EXITFREE (Rust feature `exitfree`).
EXITFREE_ONLY = {'eval_clear'}
# The file's globals.
EXTRA = ['eval_lavars_used', 'reovim_callback_depth']
# One-line definition the function scanner does not report. Only `eval/vars.c` named it, and
# the Rust `reovim_evaluator_host` that replaced vars.c names its own callback, so it is gone.
DROPPED = ['reovim_evaluator_command_sourcing']
HOSTS = '''reovim_expression_host reovim_parser_host reovim_continuation_host reovim_lvalue_host
reovim_iteration_host reovim_gc_host reovim_gc_root_host reovim_timer_host reovim_prompt_host
reovim_system_host reovim_provider_host reovim_lifecycle_host reovim_position_host
reovim_expression_completion_host reovim_message_host'''.split()
DEAD_HEADERS = ['reovim_iteration_defs.h', 'reovim_lifecycle_defs.h',
                'reovim_expression_completion_defs.h', 'reovim_message_defs.h']
# The remaining C layout of the tables whose headers are gone (must match the Rust structs).
HOST_TYPES = r"""
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 int *emsg_skip;
} ReovimIterationHost;
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 const void *user;
 int argv_index;
 const garray_T *stack;
} ReovimLifecycleHost;
typedef struct {
 const ReovimEvaluatorHost *evaluator;
 size_t context_offset,pattern_offset;
 int commands[3],contexts[7],expression_commands[5];
} ReovimExpressionCompletionHost;
typedef struct ReovimMessageHost {
 const ReovimEvaluatorHost *evaluator;
 int *did_emsg;
 const int *called_emsg;
 const bool *force_abort,*did_output;
 int *highlight,commands[5];
 bool *skip_verbose;
} ReovimMessageHost;
extern const ReovimIterationHost reovim_iteration_host;
extern const ReovimLifecycleHost reovim_lifecycle_host;
extern const ReovimExpressionCompletionHost reovim_expression_completion_host;
extern const ReovimMessageHost reovim_message_host;
size_t reovim_iteration_layout(size_t *, size_t);
size_t reovim_lifecycle_layout(size_t *, size_t);
size_t reovim_message_layout(size_t *, size_t);
"""
# Rust structs and the fields batch 16 removed from them.
REMOVED = {
    'value/expression/evaluator/iteration.rs': ('IterationHost', ['diagnostic', 'assign', 'compose']),
    'value/expression/evaluator/lifecycle.rs': ('LifecycleHost', ['initialize_variables', 'cleanup']),
    'value/expression/evaluator/message.rs': ('MessageHost', [
        'append', 'kind', 'start', 'saved_eol', 'puts_highlight', 'multiline', 'empty', 'clear',
        'end', 'has_messages', 'normal', 'error', 'execute', 'highlight_name', 'script_name',
        'verbose_enter', 'verbose_leave', 'puts', 'number', 'script_is_lua']),
}
ERRORS = '''e_illvar e_dictkey e_trailing_arg e_invarg2 e_letwrong e_cannot_mod
e_invalid_value_for_blob_nr e_nobufnr e_invarg e_invchanjob e_invchan e_invargNval
e_fast_api_disabled'''.split()

DRIVER = r'''
#include <inttypes.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/reovim_proc_defs.h"
static int failures;
#define EQ(field, expected) do { if ((intmax_t)(field) != (intmax_t)(expected)) { \
  fprintf(stderr, "%s: %jd != %jd\n", #field, (intmax_t)(field), (intmax_t)(expected)); failures++; } } while (0)
#define PTR(field, expected) do { if ((const void *)(field) != (const void *)(expected)) { \
  fprintf(stderr, "%s: %p != %p\n", #field, (const void *)(field), (const void *)(expected)); failures++; } } while (0)
#define SET(field) do { if ((const void *)(field) == NULL) { \
  fprintf(stderr, "%s is NULL\n", #field); failures++; } } while (0)
static void zero(const char *what, const void *p, size_t n)
{
  for (size_t i = 0; i < n; i++) {
    if (((const unsigned char *)p)[i]) { fprintf(stderr, "%s not zero-initialized\n", what); failures++; return; }
  }
}

// Declared inside the host-table section of eval.c.
extern void reovim_api_indirect_reovim_parser_list_object(typval_T *tv, void *out);
extern void reovim_api_indirect_reovim_parser_string_object(const char *str, void *out);
extern void reovim_api_indirect_reovim_message_multiline(const char *text, int hl, bool check,
                                                          bool history, bool *clear);

// Everything the ported callbacks call is defined here and appends to `journal`.
static char journal[16384];
static size_t journal_len;
static void note(const char *fmt, ...)
{
  va_list ap;
  va_start(ap, fmt);
  journal_len += (size_t)vsnprintf(journal + journal_len, sizeof journal - journal_len, fmt, ap);
  va_end(ap);
}
static void expect(const char *what, const char *want)
{
  if (strcmp(journal, want) != 0) {
    fprintf(stderr, "%s:\n--- got\n%s--- want\n%s", what, journal, want);
    failures++;
  }
  journal_len = 0;
  journal[0] = NUL;
}
bool semsg(const char *fmt, ...)
{
  char buf[2048];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  note("semsg:%s\n", buf);
  return true;
}
bool emsg(const char *s) { note("emsg:%s\n", s); return true; }
int smsg(int hl_id, const char *fmt, ...)
{
  char buf[2048];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  note("smsg:%d:%s\n", hl_id, buf);
  return 0;
}
int verb_msg(const char *s) { note("verb_msg:%s\n", s); return 0; }
void msg_puts(const char *s) { note("msg_puts:%s\n", s); }
void msg_puts_len(const char *const str, const ptrdiff_t len, int hl_id, bool hist)
{ note("msg_puts_len:[%s]:%td:%d:%d\n", str, len, hl_id, hist); }
bool msg_end(void) { note("msg_end\n"); return true; }
bool emsg_multiline(const char *s, const char *kind, int hl_id, bool multiline)
{ note("emsg_multiline:%s:%s:%d:%d\n", s, kind, hl_id, multiline); return true; }
void verbose_enter_scroll(void) { note("verbose_enter_scroll\n"); }
void verbose_leave_scroll(void) { note("verbose_leave_scroll\n"); }
// var_check_fixed, get_vim_var_tv, prepare_vimvar, restore_vimvar, set_vim_var_nr, ui_has,
// op_global_reg_iter, mark_global_iter and mark_get are Rust exports now (their C files are
// retired); the callbacks that call them are compared with direct calls instead.
// Objects the callbacks read, unless libreovim_core.a already defines them (RUST_DEFINES_*).
#ifndef RUST_DEFINES_aucmd_win_vec
__typeof__(aucmd_win_vec) aucmd_win_vec;
#endif
#ifndef RUST_DEFINES_reovim_proc_host
const ReovimProcHost reovim_proc_host = { .status = offsetof(Proc, status),
                                          .stopped_time = offsetof(Proc, stopped_time) };
#endif
ERROR_DEFINITIONS

static void check_expression(void)
{
  const ReovimExpressionHost *h = &reovim_expression_host;
  PTR(h->value, &reovim_value_host);
  h->argument_error("E%d: argument", 5);
  h->prefix_error("E%d: prefix %s", 7, "x");
  expect("expression errors", "semsg:E5: argument\nsemsg:E7: prefix x\n");
  typval_T tv = { .v_type = VAR_NUMBER, .vval.v_number = 3 };
  double f = 0;
  EQ(h->float_check(&tv, &f), true); EQ(f == 3.0, true);
  tv = (typval_T){ .v_type = VAR_FLOAT, .vval.v_float = 2.5 };
  EQ(h->float_check(&tv, &f), true); EQ(f == 2.5, true);
  tv = (typval_T){ .v_type = VAR_STRING, .vval.v_string = "s" };
  EQ(h->float_check(&tv, &f), false);
  expect("tv_get_float_chk", "semsg:E808: Number or Float required\n");
  PTR(h->internal_error, internal_error); PTR(h->realloc, xrealloc);
  PTR(h->string_alloc, xmalloc);  // reovim_expression_string_alloc: xmalloc(n)
  PTR(h->breaks, utf8proc_grapheme_break_stateful);
  PTR(h->arabic, &p_arshape); PTR(h->termbidi, &p_tbidi);
  PTR(h->chartab, reovim_chartab); PTR(h->head_off, utf_head_off);
  buf_T *buf = calloc(1, sizeof(buf_T));
  buf->b_ml.ml_line_count = 42;
  EQ(h->line_count(buf), 42);
  SET(h->line_position);
  PTR(h->did_emsg, &did_emsg); PTR(h->copy_id, get_copyID);
  PTR(h->encode_write, encode_list_write); PTR(h->strnicmp, mb_strnicmp);
  PTR(h->prefix_compare, strncasecmp);  // STRNICMP(a, b, n) with HAVE_STRNCASECMP
  PTR(h->init_seed, reovim_expression_seed); PTR(h->lua_copy, api_new_luaref);
  PTR(h->lua_string, nlua_funcref_str);  // reovim_expression_lua_string
  char cb[8], cb_want[8];
  h->callback_format(cb, sizeof cb, "<%s>", "function-name");  // truncates like snprintf
  snprintf(cb_want, sizeof cb_want, "<%s>", "function-name");
  EQ(strcmp(cb, cb_want), 0);
  PTR(h->callback_call, callback_call); PTR(h->encode_echo, encode_tv2echo);
  // uint8_t flags reach var_check_fixed(int) unchanged.
  EQ(h->fixed_check(DI_FLAGS_FIX | 0x80, "name", 2), var_check_fixed(DI_FLAGS_FIX | 0x80, "na", 2));
  EQ(h->fixed_check(0x80 | DI_FLAGS_RO, "name", 2), false);
  journal_len = 0; journal[0] = NUL;
  PTR(h->get_var(0), get_vim_var_tv(VV_KEY)); PTR(h->get_var(1), get_vim_var_tv(VV_VAL));
  EQ(get_vim_var_tv(VV_KEY) == get_vim_var_tv(VV_VAL), false);
  SET(h->prepare_var); SET(h->restore_var);
  PTR(h->evaluate, eval_expr_typval); PTR(h->do_cmdline, do_cmdline_cmd);
  PTR(h->called_emsg, &called_emsg);
  PTR(h->partial_name, partial_name);  // reovim_expression_partial_name
}

static void check_parser(void)
{
  const ReovimParserHost *h = &reovim_parser_host;
  SET(h->recurse); EQ(*h->recurse, 0); SET(h->copy_recurse); EQ(*h->copy_recurse, 0);
  EQ(h->recurse == h->copy_recurse, false);
#ifdef _MSC_VER
  EQ(h->recursion_limit, 300);
#else
  EQ(h->recursion_limit, 1000);
#endif
  EQ(h->invalid_option, kOptInvalid);
  PTR(h->option_hidden, is_option_hidden);  // reovim_parser_option_hidden
  PTR(h->script_context, &current_sctx);
  win_T *w = calloc(1, sizeof(win_T));
  w->w_p_script_ctx[kWinOptFoldexpr] = (sctx_T){ .sc_sid = 11, .sc_seq = 12, .sc_lnum = 13, .sc_chan = 14 };
  w->w_p_fdt = "text"; w->w_p_fde = "expr";
  sctx_T c = h->window_context(w);
  EQ(c.sc_sid, 11); EQ(c.sc_seq, 12); EQ(c.sc_lnum, 13); EQ(c.sc_chan, 14);
  EQ(strcmp(h->window_expression(w, true), "text"), 0);
  EQ(strcmp(h->window_expression(w, false), "expr"), 0);
  Object o;
  memset(&o, 0xAB, sizeof o);
  h->empty_object(&o);
  EQ(o.type, kObjectTypeString); PTR(o.data.string.data, NULL); EQ(o.data.string.size, 0);
  PTR(h->list_object, reovim_api_indirect_reovim_parser_list_object);
  PTR(h->string_object, reovim_api_indirect_reovim_parser_string_object);
  const ReovimContinuationHost *k = &reovim_continuation_host;
  PTR(k->parser, &reovim_parser_host); PTR(k->variable, &reovim_variable_host);
  PTR(k->user, &reovim_user_host); PTR(k->codec, &reovim_codec_host);
}

static void check_lvalue_iteration(void)
{
  const ReovimLValueHost *h = &reovim_lvalue_host;
  PTR(h->evaluator, &reovim_evaluator_host); PTR(h->user, &reovim_user_function_host);
  PTR(h->vim_dictionary, get_vimvar_dict);
  for (int code = 0; code <= 17; code++) { h->diagnostic(code, "abcdef", 3); }
  expect("lvalue diagnostics",
         "semsg:E461: Illegal variable name: abcdef\n"
         "semsg:E716: Key not present in Dictionary: \"abcdef\"\n"
         "semsg:E1203: Dot can only be used on a dictionary: abcdef\n"
         "emsg:E689: Can only index a List, Dictionary or Blob\n"
         "emsg:E708: [:] must come last\n"
         "emsg:E713: Cannot use empty key after .\n"
         "emsg:E719: Cannot slice a Dictionary\n"
         "emsg:E709: [:] requires a List or Blob value\n"
         "emsg:E111: Missing ']'\n"
         "semsg:E488: Trailing characters: abcdef\n"
         "semsg:E475: Invalid argument: abcdef\n"
         "semsg:E121: Undefined variable: abc\n"
         "semsg:E461: Illegal variable name: abcdef\n"
         "semsg:E734: Wrong variable type for abcdef=\n"
         "emsg:E995: Cannot modify existing variable\n"
         "emsg:E996: Cannot lock a range\n"
         "emsg:E996: Cannot lock a list or dict\n");
  PTR(h->severe, &emsg_severe); PTR(h->set_constant, set_var_const);
  h->invalid_blob(0x1FF);
  // errors.h spells the format "0x" PRIX64 without a '%', so C prints it literally too.
  expect("invalid blob", "semsg:E1239: Invalid value for blob: 0x" PRIX64 "\n");

  const ReovimIterationHost *i = &reovim_iteration_host;
  PTR(i->evaluator, &reovim_evaluator_host); PTR(i->emsg_skip, &emsg_skip);
  size_t got[16];
  const size_t want[] = {sizeof(ReovimIterationHost), _Alignof(ReovimIterationHost),
                         offsetof(ReovimIterationHost, evaluator),
                         offsetof(ReovimIterationHost, emsg_skip)};
  EQ(reovim_iteration_layout(got, 16) > 4, true);  // the ForInfo layout follows
  for (size_t n = 0; n < 4; n++) { EQ(got[n], want[n]); }
}

static void check_gc(void)
{
  const ReovimGcHost *g = &reovim_gc_host;
  PTR(g->evaluator, &reovim_evaluator_host); PTR(g->user, &reovim_user_function_host);
  PTR(g->fatal, abort); PTR(g->root, &reovim_gc_root_host);
  const ReovimGcRootHost *h = &reovim_gc_root_host;
  PTR(h->stack, &exestack); PTR(h->want, &want_garbage_collect);
  PTR(h->may, &may_garbage_collect); PTR(h->at_exit, &garbage_collect_at_exit);
  PTR(h->copy_id, get_copyID); PTR(h->script_count, reovim_gc_script_count);
  PTR(h->script_table, reovim_gc_script_table); PTR(h->globals, reovim_gc_global_table);
  PTR(h->vimvars, reovim_gc_vim_table);
  PTR(h->buffers, &firstbuf); PTR(h->tabs, &first_tabpage); PTR(h->current_tab, &curtab);
  PTR(h->windows, &firstwin);
  const size_t buffer[] = {offsetof(buf_T,b_next),offsetof(buf_T,b_bufvar)+offsetof(ScopeDictDictItem,di_tv),offsetof(buf_T,b_prompt_callback),offsetof(buf_T,b_prompt_interrupt),offsetof(buf_T,b_cfu_cb),offsetof(buf_T,b_ofu_cb),offsetof(buf_T,b_tsrfu_cb),offsetof(buf_T,b_tfu_cb),offsetof(buf_T,b_ffu_cb),offsetof(buf_T,b_p_cpt_cb),offsetof(buf_T,b_p_cpt_count)};
  for (size_t n = 0; n < 11; n++) { EQ(h->buffer_offsets[n], buffer[n]); }
  EQ(h->tab_offsets[0], offsetof(tabpage_T, tp_next));
  EQ(h->tab_offsets[1], offsetof(tabpage_T, tp_firstwin));
  EQ(h->tab_offsets[2], offsetof(tabpage_T, tp_winvar) + offsetof(ScopeDictDictItem, di_tv));
  EQ(h->window_offsets[0], offsetof(win_T, w_next));
  EQ(h->window_offsets[1], offsetof(win_T, w_winvar) + offsetof(ScopeDictDictItem, di_tv));
  aucmdwin_T wins[3] = {{(win_T *)0x10, false}, {(win_T *)0x20, true}, {(win_T *)0x30, false}};
  aucmd_win_vec.items = wins; aucmd_win_vec.size = 3; aucmd_win_vec.capacity = 3;
  EQ(h->autocmd_count(), AUCMD_WIN_COUNT);
  PTR(h->autocmd_window(0), aucmd_win[0].auc_win); PTR(h->autocmd_window(2), aucmd_win[2].auc_win);
  PTR(h->special[0], set_ref_in_insexpand_funcs); PTR(h->special[1], set_ref_in_opfunc);
  PTR(h->special[2], set_ref_in_tagfunc); PTR(h->special[3], set_ref_in_findfunc);
  PTR(h->special[4], set_ref_in_quickfix);
  PTR(h->completions, set_ref_in_cpt_callbacks);
  {
    yankreg_T reg; char name = NUL; bool unnamed = false; xfmark_T mark;
    PTR(h->registers(NULL), op_global_reg_iter(NULL, &name, &reg, &unnamed));
    name = NUL;
    PTR(h->marks(NULL), mark_global_iter(NULL, &name, &mark));
  }
  PTR(h->channels, &channels); SET(h->timers); PTR(h->timers, reovim_timer_host.map);
  EQ(h->channel_offsets[0], offsetof(Channel, on_data));
  EQ(h->channel_offsets[1], offsetof(Channel, on_stderr));
  EQ(h->channel_offsets[2], offsetof(Channel, on_exit));
  EQ(h->timer_offset, offsetof(timer_T, callback));
  PTR(h->verbose, &p_verbose);
  h->aborted_message();
  expect("gc aborted", "verb_msg:Not enough memory to set references, garbage collection aborted!\n");
}

static void check_timer(void)
{
  const ReovimTimerHost *h = &reovim_timer_host;
  PTR(h->evaluator, &reovim_evaluator_host);
  SET(h->map); zero("timers", h->map, sizeof(PMap(uint64_t)));
  SET(h->next_id); EQ(*h->next_id, 1);
  EQ(h->size, sizeof(timer_T));
  const size_t timer[] = {offsetof(timer_T,tw),offsetof(timer_T,timer_id),offsetof(timer_T,repeat_count),offsetof(timer_T,refcount),offsetof(timer_T,emsg_count),offsetof(timer_T,timeout),offsetof(timer_T,stopped),offsetof(timer_T,paused),offsetof(timer_T,callback)};
  for (size_t n = 0; n < 9; n++) { EQ(h->offsets[n], timer[n]); }
  EQ(h->watcher_offsets[0], offsetof(TimeWatcher, events));
  EQ(h->watcher_offsets[1], offsetof(TimeWatcher, blockable));
  PTR(h->did_emsg, &did_emsg); PTR(h->called_emsg, &called_emsg); PTR(h->thrown, &did_throw);
  PTR(h->pressed, get_pressedreturn); PTR(h->set_pressed, set_pressedreturn);
  PTR(h->discard_exception, discard_current_exception);
  SET(h->initialize); SET(h->new_queue);
  // reovim_timer_free_queue / watcher_start / watcher_stop / watcher_close
  PTR(h->free_queue, multiqueue_free); PTR(h->start, time_watcher_start);
  PTR(h->stop, time_watcher_stop); PTR(h->close, time_watcher_close);
  PTR(h->due, timer_due_cb); SET(h->closed);
}

static void check_prompt_system(void)
{
  const ReovimPromptHost *h = &reovim_prompt_host;
  PTR(h->evaluator, &reovim_evaluator_host); PTR(h->buffer, &curbuf); PTR(h->window, &curwin);
  const size_t prompt[] = {offsetof(buf_T,b_ml.ml_line_count),offsetof(buf_T,b_prompt_start.mark.lnum),offsetof(buf_T,b_prompt_start.mark.col),offsetof(buf_T,b_prompt_callback),offsetof(buf_T,b_prompt_interrupt),offsetof(buf_T,b_prompt_append_new_line),offsetof(win_T,w_cursor.lnum)};
  for (size_t n = 0; n < 7; n++) { EQ(h->offsets[n], prompt[n]); }
  // reovim_prompt_is_prompt / line / clear_undo / text
  PTR(h->is_prompt, bt_prompt); PTR(h->line, ml_get_buf);
  PTR(h->append, ml_append); PTR(h->appended, appended_lines_mark);
  PTR(h->clear_undo, u_clearallandblockfree); PTR(h->lookup, &reovim_buffer_builtin_host);
  PTR(h->text, buf_prompt_text);

  const ReovimSystemHost *s = &reovim_system_host;
  PTR(s->evaluator, &reovim_evaluator_host);
  PTR(s->find_buffer, buflist_findnr);  // reovim_system_find_buffer
  buf_T *buf = calloc(1, sizeof(buf_T));
  buf->b_ml.ml_line_count = 77;
  EQ(s->lines(buf), 77);
  PTR(s->line, ml_get_buf);  // reovim_system_line
  s->missing_buffer(7);
  for (int code = 0; code <= 4; code++) { s->diagnostic(code, "prog"); }
  expect("system diagnostics", "semsg:E86: Buffer 7 does not exist\n"
         "semsg:E475: Invalid argument: prog\n"
         "emsg:E474: Invalid argument\n"
         "semsg:E475: Invalid value for argument cmd: 'prog' is not executable\n"
         "emsg:E900: Invalid channel id: not a job\n"
         "emsg:E900: Invalid channel id\n");
  PTR(s->shell_argv, shell_build_argv); PTR(s->free_argv, shell_free_argv);
  PTR(s->executable, os_can_exe);
  PTR(s->profiling, &do_profiling); EQ(s->profile_yes, PROF_YES); PTR(s->verbose, &p_verbose);
  PTR(s->describe, shell_argv_to_str);
  s->verbose_message("ls");
  expect("system messages", "verbose_enter_scroll\nsmsg:0:Executing command: \"ls\"\n"
         "msg_puts:\n\n\nverbose_leave_scroll\n");
  s->shell_error(3);
  EQ(get_vim_var_tv(VV_SHELL_ERROR)->vval.v_number, 3);
  PTR(s->profile_enter, prof_child_enter); PTR(s->profile_exit, prof_child_exit);
  PTR(s->execute, os_system);
#ifdef USE_CRNL
  EQ(s->crnl, true);
#else
  EQ(s->crnl, false);
#endif
  PTR(s->reader_free, reovim_channel_reader_free_native);
  PTR(s->channels, &channels);
  EQ(s->channel_type, offsetof(Channel, streamtype));
  EQ(s->channel_process, offsetof(Channel, stream.proc));
  EQ(s->process_type, kChannelStreamProc);
  Proc proc = { .status = -1, .stopped_time = 0 };
  EQ(s->process_stopped(&proc), proc_is_stopped(&proc));
  proc.stopped_time = 5;
  EQ(s->process_stopped(&proc), proc_is_stopped(&proc));
  proc = (Proc){ .status = 0 };
  EQ(s->process_stopped(&proc), proc_is_stopped(&proc));
}

static void check_provider_lifecycle(void)
{
  const ReovimProviderHost *h = &reovim_provider_host;
  PTR(h->evaluator, &reovim_evaluator_host); PTR(h->user, &reovim_user_function_host);
  PTR(h->scope, &provider_caller_scope); PTR(h->script, &current_sctx); PTR(h->stack, &exestack);
  PTR(h->filename, &autocmd_fname); PTR(h->pattern, &autocmd_match);
  PTR(h->full, &autocmd_fname_full); PTR(h->buffer, &autocmd_bufnr);
  PTR(h->nesting, &provider_call_nesting); PTR(h->deferred_safe, nlua_is_deferred_safe);
  PTR(h->load_plugins, &p_lpl);
  for (int code = 0; code <= 4; code++) { h->diagnostic(code, "py", "f"); }
  expect("provider diagnostics",
         "semsg:E5560: Vimscript function must not be called in a fast event context\n"
         "semsg:provider: py: missing required variable g:loaded_py_provider\n"
         "semsg:provider: py: g:loaded_py_provider=2 but f is not defined\n"
         "semsg:E319: No \"py\" provider found. Run \":checkhealth vim.provider\"\n");

  const ReovimLifecycleHost *l = &reovim_lifecycle_host;
  PTR(l->evaluator, &reovim_evaluator_host); PTR(l->user, &reovim_user_function_host);
  EQ(l->argv_index, VV_ARGV); PTR(l->stack, &exestack);
  size_t got[16];
  const size_t want[] = {sizeof(ReovimLifecycleHost), _Alignof(ReovimLifecycleHost),
                         offsetof(ReovimLifecycleHost, evaluator), offsetof(ReovimLifecycleHost, user),
                         offsetof(ReovimLifecycleHost, argv_index), offsetof(ReovimLifecycleHost, stack)};
  EQ(reovim_lifecycle_layout(got, 16), 6);
  for (size_t n = 0; n < 6; n++) { EQ(got[n], want[n]); }
}

static void check_position_completion(void)
{
  const ReovimPositionHost *h = &reovim_position_host;
  PTR(h->evaluator, &reovim_evaluator_host);
  SET(h->result); zero("reovim_position_result", h->result, sizeof(pos_T));
  PTR(h->current_window, &curwin); PTR(h->visual_active, &VIsual_active); PTR(h->visual, &VIsual);
  EQ(h->offsets[0], offsetof(win_T, w_buffer)); EQ(h->offsets[1], offsetof(win_T, w_cursor));
  EQ(h->offsets[2], offsetof(win_T, w_topline)); EQ(h->offsets[3], offsetof(win_T, w_botline));
  EQ(h->offsets[4], offsetof(buf_T, b_ml.ml_line_count));
  EQ(h->mark_number, offsetof(fmark_T, fnum));
  PTR(h->line, ml_get_buf); PTR(h->line_length, ml_get_buf_len);  // reovim_position_line(_length)
  SET(h->mark);  // mark_get(buffer, window, NULL, kMarkAll, name) needs a live buffer

  const ReovimExpressionCompletionHost *c = &reovim_expression_completion_host;
  PTR(c->evaluator, &reovim_evaluator_host);
  EQ(c->context_offset, offsetof(expand_T, xp_context));
  EQ(c->pattern_offset, offsetof(expand_T, xp_pattern));
  const int commands[] = {CMD_let, CMD_const, CMD_call};
  const int contexts[] = {EXPAND_USER_VARS, EXPAND_FUNCTIONS, EXPAND_EXPRESSION, EXPAND_NOTHING,
                          EXPAND_SETTINGS, EXPAND_ENV_VARS, EXPAND_COMMANDS};
  const int expressions[] = {CMD_execute, CMD_echo, CMD_echon, CMD_echomsg, CMD_echoerr};
  for (size_t n = 0; n < 3; n++) { EQ(c->commands[n], commands[n]); }
  for (size_t n = 0; n < 7; n++) { EQ(c->contexts[n], contexts[n]); }
  for (size_t n = 0; n < 5; n++) { EQ(c->expression_commands[n], expressions[n]); }
}

static void check_message(void)
{
  const ReovimMessageHost *h = &reovim_message_host;
  PTR(h->evaluator, &reovim_evaluator_host); PTR(h->did_emsg, &did_emsg);
  PTR(h->called_emsg, &called_emsg); PTR(h->force_abort, &force_abort);
  PTR(h->did_output, &msg_didout);
  SET(h->highlight); EQ(*h->highlight, 0);
  const int commands[] = {CMD_echo, CMD_echon, CMD_execute, CMD_echomsg, CMD_echoerr};
  for (size_t n = 0; n < 5; n++) { EQ(h->commands[n], commands[n]); }
  PTR(h->skip_verbose, &msg_ext_skip_verbose);
  // reovim_message_execute_line (now called directly by message.rs) passes
  // DOCMD_NOWAIT | DOCMD_VERBOSE to do_cmdline.
  EQ(RUST_DOCMD_NOWAIT_VERBOSE, DOCMD_NOWAIT | DOCMD_VERBOSE);
  size_t got[16];
  const size_t want[] = {sizeof(ReovimMessageHost), _Alignof(ReovimMessageHost),
                         offsetof(ReovimMessageHost, evaluator), offsetof(ReovimMessageHost, did_emsg),
                         offsetof(ReovimMessageHost, called_emsg), offsetof(ReovimMessageHost, force_abort),
                         offsetof(ReovimMessageHost, did_output), offsetof(ReovimMessageHost, highlight),
                         offsetof(ReovimMessageHost, commands), offsetof(ReovimMessageHost, skip_verbose)};
  EQ(reovim_message_layout(got, 16), 10);
  for (size_t n = 0; n < 10; n++) { EQ(got[n], want[n]); }
}

static void check_state(void)
{
  PTR(eval_lavars_used, NULL); EQ(reovim_callback_depth, 0);
  extern const size_t reovim_eval_native_layout[6];
  const size_t layout[] = {offsetof(buf_T, b_ml.ml_line_count),
                           offsetof(win_T, w_p_script_ctx) + kWinOptFoldexpr * sizeof(sctx_T),
                           offsetof(win_T, w_p_fdt), offsetof(win_T, w_p_fde),
                           sizeof(yankreg_T), sizeof(xfmark_T)};
  for (size_t n = 0; n < 6; n++) { EQ(reovim_eval_native_layout[n], layout[n]); }
  EQ(_Alignof(yankreg_T) <= 8, true); EQ(_Alignof(xfmark_T) <= 8, true);
  // Entry points reach the same Rust kernels as the C wrappers.
  EQ(num_divide(7, 2), 3); EQ(num_divide(1, 0), VARNUMBER_MAX);
  EQ(num_divide(0, 0), VARNUMBER_MIN); EQ(num_modulus(7, 3), 1); EQ(num_modulus(7, 0), 0);
  EQ(eval_isnamec('a'), true); EQ(eval_isnamec1('1'), false); EQ(eval_isdictc('_'), true); EQ(eval_isdictc('-'), false);
}

int main(int argc, char **argv)
{
  (void)argc; (void)argv;
  check_expression();
  check_parser();
  check_lvalue_iteration();
  check_gc();
  check_timer();
  check_prompt_system();
  check_provider_lifecycle();
  check_position_completion();
  check_message();
  check_state();
  if (failures) { fprintf(stderr, "%d failures\n", failures); return 1; }
  printf("ok\n");
  return 0;
}
'''


def objects(build, name):
    return sorted(str(p.relative_to(build))
                  for p in build.glob('src/nvim/CMakeFiles/nvim_bin.dir/'+name+'.o'))


def on_build(name):
    return subprocess.run(['unifdef', '-DREOVIM_RUST_CORE', '-x2', str(NVIM/name)],
                          capture_output=True, text=True, check=True).stdout


def on_build_exports(text):
    """Non-static function definitions of the REOVIM_RUST_CORE=ON preprocessed source."""
    with tempfile.NamedTemporaryFile(mode='w', suffix='.c') as file:
        file.write(text)
        file.flush()
        found = vim_functions(file.name)
    return sorted(name for name, entry in found.items() if not entry[2].startswith('static'))


def error_definitions(defined):
    """Definitions of the `e_*` messages the callbacks use, with their errors.h texts."""
    text = (NVIM/'errors.h').read_text()
    out = []
    for name in ERRORS:
        m = re.search(r'EXTERN const char ' + name + r'\[\] INIT\(= N_\((.*)\)\);', text)
        assert m, name
        if name not in defined:
            out.append(f'const char {name}[] = {m.group(1)};\n')
    return ''.join(out)


def check_removed():
    """The batch 16 fields are gone from the Rust structs and from the table mirrors."""
    src = ROOT/'crates/core/src'
    hosts = (ROOT/'crates/expr/src/value/expression/evaluator/retired/hosts.rs').read_text()
    assert 'reovim_cleanup_host' not in hosts
    for path, (struct, fields) in REMOVED.items():
        text = (src/path).read_text()
        body = re.search(r'pub struct ' + struct + r' \{(.*?)\n\}', text, re.S).group(1)
        table = struct.replace('Host', 'Table')
        mirror = re.search(r'pub struct ' + table + r' \{(.*?)\n\}', hosts, re.S).group(1)
        for field in fields:
            assert not re.search(r'^\s*' + field + r':', body, re.M), (struct, field)
            assert not re.search(r'^\s*' + field + r':', mirror, re.M), (table, field)
            assert f'(h.{field})(' not in text, (struct, field)


def main():
    # (a) objects
    assert not objects(ROOT/'build/reovim', FILE), objects(ROOT/'build/reovim', FILE)
    assert len(objects(ROOT/'build/baseline', FILE)) == 1, FILE

    # (c) symbols
    source = on_build(FILE)
    found = on_build_exports(source)
    assert found == sorted(EXPORTS), sorted(set(found) ^ set(EXPORTS))
    for name in EXTRA:
        assert re.search(r'^\w[\w *]*\b' + name + r'\b', source, re.M), name
    expected = [s for s in EXPORTS if s not in EXITFREE_ONLY] + EXTRA + HOSTS
    expected.append('reovim_eval_native_layout')
    nm = subprocess.run([nm_tool(), '-g', '--defined-only', str(ARCHIVE)], capture_output=True,
                        text=True).stdout
    prefix = '_' if sys.platform == 'darwin' else ''
    defined = {line.split()[-1][len(prefix):] for line in nm.splitlines()
               if len(line.split()) == 3 and line.split()[1] in 'TDSBR'}
    missing = [s for s in expected if s not in defined]
    assert not missing, missing
    for name in DROPPED:
        assert re.search(r'^bool ' + name + r'\(', source, re.M), name
        assert name not in defined, name
        users = subprocess.run(['grep', '-rlw', name, str(NVIM)], capture_output=True,
                               text=True).stdout.split()
        assert all(u.endswith(('/eval.c', '/eval/vars.c', '_defs.h')) for u in users), users

    # (b) host tables: the driver uses the ON-build prologue of eval.c (its includes, file-local
    # types and the host-table headers), up to its generated declarations.
    marker = '#include "eval.c.generated.h"\n'
    prologue = source[:source.index(marker)]
    for header in DEAD_HEADERS:
        assert not (NVIM/header).exists(), header
        prologue = prologue.replace(f'#include "nvim/{header}"\n', '')
    assert 'reovim_message_defs.h' not in prologue
    prologue += HOST_TYPES
    check_removed()
    OUT.mkdir(parents=True, exist_ok=True)
    driver = prologue + DRIVER.replace('ERROR_DEFINITIONS', error_definitions(defined))
    driver = driver.replace('static void check_expression(void)',
                            'static char want_buf[1024];\nstatic void check_expression(void)', 1)
    (OUT/'driver.c').write_text(driver)
    flags = ['cc', '-std=gnu11', '-O1', '-g', '-w', '-DREOVIM_RUST_CORE', '-D_GNU_SOURCE',
             '-DUTF8PROC_STATIC', '-DHAVE_UNIBILIUM', '-DNDEBUG', '-I/opt/homebrew/include',
             '-I/opt/homebrew/include/luajit-2.1']
    flags += ['-DRUST_DEFINES_' + n for n in ('aucmd_win_vec', 'reovim_proc_host') if n in defined]
    hosts_rs = ROOT/'crates/expr/src/value/expression/evaluator/retired/hosts.rs'
    docmd = re.search(r'^const DOCMD_NOWAIT_VERBOSE: i32 = (\d+);', hosts_rs.read_text(), re.M)
    assert docmd, 'DOCMD_NOWAIT_VERBOSE'
    flags.append('-DRUST_DOCMD_NOWAIT_VERBOSE=' + docmd.group(1))
    flags += ['-I'+str(ROOT/p) for p in ['build/reovim/src/nvim/auto', 'build/reovim/include',
                                          'build/reovim/cmake.config', 'upstream/neovim/src','tests/retired_headers']]
    binary = OUT/'driver'
    link(flags+[str(OUT/'driver.c'), str(ARCHIVE),
                *(['-Wl,-dead_strip'] if sys.platform == 'darwin' else
                  ['-Wl,--gc-sections']), '-o', str(binary)], OUT/'link_stubs.c')
    run = subprocess.run([str(binary)], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         text=True)
    assert run.returncode == 0 and run.stdout == 'ok\n', run.stderr
    print(f'{FILE} retired; {len(HOSTS)} host tables matched; '
          f'{len(expected)} symbols defined by libreovim_core.a')


if __name__ == '__main__':
    main()
