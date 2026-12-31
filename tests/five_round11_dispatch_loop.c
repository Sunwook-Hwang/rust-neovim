#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "nvim/api/private/helpers.h"
#include "nvim/autocmd.h"
#include "nvim/autocmd_defs.h"
#include "nvim/buffer.h"
#include "nvim/buffer_defs.h"
#include "nvim/globals.h"
#include "nvim/memory.h"
#include "nvim/charset.h"
#include "nvim/strings.h"
#include "nvim/message.h"
#include "nvim/ascii_defs.h"
#include "nvim/gettext_defs.h"
#include "nvim/option_vars.h"
#include "nvim/vim_defs.h"
#include "nvim/eval.h"
#include "nvim/eval/vars.h"
#include "nvim/eval/typval.h"
#include "nvim/ex_docmd.h"
#include "nvim/ex_eval.h"
#include "nvim/insexpand.h"
#include "nvim/state.h"
#include "nvim/option.h"
#include "nvim/reovim_autocmd_dispatch_defs.h"
static AutoCmdVec fixture_commands[NUM_EVENTS];
static int fixture_blocked,fixture_recording,fixture_type_length,fixture_state,fixture_calls,fixture_variant;
static bool fixture_changed,fixture_hold,fixture_completion;
static char *fixture_ignore;
static Array trace;
static void log_number(int op,int number){Array row=ARRAY_DICT_INIT;ADD(row,INTEGER_OBJ(op));ADD(row,INTEGER_OBJ(number));ADD(trace,ARRAY_OBJ(row));}
static int fixture_get_state(void){log_number(0,fixture_state);return fixture_state;}
static bool fixture_completing(void){log_number(1,fixture_completion);return fixture_completion;}
static bool fixture_aborting(void){bool value=fixture_variant==4||fixture_variant==5&&fixture_calls>0;log_number(2,value);return value;}
static bool fixture_should_abort(int retval){log_number(3,retval);return fixture_variant==6||retval==FAIL&&fixture_variant==7;}
static bool fixture_apply(event_T event,char *fname,char *io,bool force,int group,buf_T *buf,exarg_T *eap,Object *data){
 Array row=ARRAY_DICT_INIT;ADD(row,INTEGER_OBJ(4));ADD(row,INTEGER_OBJ(event));ADD(row,STRING_OBJ(cstr_to_string(fname)));ADD(row,STRING_OBJ(cstr_to_string(io)));ADD(row,BOOLEAN_OBJ(force));ADD(row,INTEGER_OBJ(group));ADD(row,BOOLEAN_OBJ(buf==curbuf));ADD(row,BOOLEAN_OBJ(eap!=NULL));ADD(row,BOOLEAN_OBJ(data!=NULL));ADD(trace,ARRAY_OBJ(row));fixture_calls++;return fixture_variant%3==1||(fixture_variant%3==2&&fixture_calls%2==0);
}
static char *fixture_response(void){log_number(5,0);return fixture_variant==7?NULL:(char *)"response-目录";}
static void fixture_termresponse(String s){Array row=ARRAY_DICT_INIT;ADD(row,INTEGER_OBJ(6));ADD(row,STRING_OBJ(copy_string(s,NULL)));ADD(row,BOOLEAN_OBJ(s.data==NULL));ADD(trace,ARRAY_OBJ(row));if(fixture_variant==5){xfree(fixture_ignore);fixture_ignore=xstrdup("User");}fixture_changed=true;}
static void fixture_set_ignore(char *s){Array row=ARRAY_DICT_INIT;ADD(row,INTEGER_OBJ(7));ADD(row,STRING_OBJ(cstr_to_string(s)));ADD(trace,ARRAY_OBJ(row));char *copy=xstrdup(s);xfree(fixture_ignore);fixture_ignore=copy;}
static void fixture_set_option(int opt,OptVal val,int flags,scid_T sid){fixture_set_ignore(val.data.string.data);}
static void fixture_message(int op,const char *s){Array row=ARRAY_DICT_INIT;ADD(row,INTEGER_OBJ(8));ADD(row,INTEGER_OBJ(op));ADD(row,STRING_OBJ(cstr_to_string(s)));ADD(trace,ARRAY_OBJ(row));}
static void fixture_smsg(int hl,const char *fmt,const char *s){fixture_message(1,s);}
static int fixture_emsg(const char *s){fixture_message(0,NULL);return 0;}
#define autocmds fixture_commands
#define autocmd_blocked fixture_blocked
#define termresponse_changed fixture_changed
#define did_cursorhold fixture_hold
#define reg_recording fixture_recording
#define typebuf fixture_typebuf
#define p_ei fixture_ignore
#define get_real_state fixture_get_state
#define ins_compl_active fixture_completing
#define aborting fixture_aborting
#define should_abort fixture_should_abort
#define apply_autocmds_group fixture_apply
#define get_vim_var_str(idx) fixture_response()
#define do_termresponse_autocmd fixture_termresponse
#define set_option_direct fixture_set_option
#define smsg fixture_smsg
#define emsg fixture_emsg
static typebuf_T fixture_typebuf;
bool native_has_event(event_T event);
static bool native_has_cursorhold(void);
bool native_trigger_cursorhold(void);
bool native_apply_autocmds(event_T event, char *fname, char *fname_io, bool force, buf_T *buf);
bool native_apply_autocmds_exarg(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                          exarg_T *eap);
bool native_apply_autocmds_retval(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                           int *retval);
void native_block_autocmds(void);
void native_unblock_autocmds(void);
bool native_is_autocmd_blocked(void);
char *native_au_event_disable(char *what);
void native_au_event_restore(char *old_ei);
int native_do_doautocmd(char *arg_start, bool do_msg, bool *did_something);
static int native_arg_augroup_get(char **argp);
static char *native_arg_event_skip(char *arg, bool have_group);
bool native_has_event(event_T event) FUNC_ATTR_PURE FUNC_ATTR_WARN_UNUSED_RESULT
{
  return kv_size(autocmds[(int)event]) != 0;
}
static bool native_has_cursorhold(void) FUNC_ATTR_PURE FUNC_ATTR_WARN_UNUSED_RESULT
{
  return native_has_event((get_real_state() == MODE_NORMAL_BUSY ? EVENT_CURSORHOLD : EVENT_CURSORHOLDI));
}
bool native_trigger_cursorhold(void) FUNC_ATTR_PURE FUNC_ATTR_WARN_UNUSED_RESULT
{
  if (!did_cursorhold && native_has_cursorhold() && reg_recording == 0
      && typebuf.tb_len == 0 && !ins_compl_active()) {
    int state = get_real_state();
    if (state == MODE_NORMAL_BUSY || (state & MODE_INSERT) != 0) {
      return true;
    }
  }
  return false;
}
bool native_apply_autocmds(event_T event, char *fname, char *fname_io, bool force, buf_T *buf)
{
  return apply_autocmds_group(event, fname, fname_io, force, AUGROUP_ALL, buf, NULL, NULL);
}
bool native_apply_autocmds_exarg(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                          exarg_T *eap)
{
  return apply_autocmds_group(event, fname, fname_io, force, AUGROUP_ALL, buf, eap, NULL);
}
bool native_apply_autocmds_retval(event_T event, char *fname, char *fname_io, bool force, buf_T *buf,
                           int *retval)
{
  if (should_abort(*retval)) {
    return false;
  }

  bool did_cmd = apply_autocmds_group(event, fname, fname_io, force, AUGROUP_ALL, buf, NULL, NULL);
  if (did_cmd && aborting()) {
    *retval = FAIL;
  }
  return did_cmd;
}
void native_block_autocmds(void)
{
  // Detect if v:termresponse is set while blocked.
  if (!native_is_autocmd_blocked()) {
    termresponse_changed = false;
  }
  autocmd_blocked++;
}
void native_unblock_autocmds(void)
{
  autocmd_blocked--;

  // When v:termresponse was set while autocommands were blocked, trigger
  // the autocommands now.  Esp. useful when executing a shell command
  // during startup (nvim -d).
  if (!native_is_autocmd_blocked() && termresponse_changed && native_has_event(EVENT_TERMRESPONSE)) {
    // Copied to a new allocation, as termresponse may be freed during the event.
    const String sequence = cstr_to_string(get_vim_var_str(VV_TERMRESPONSE));
    do_termresponse_autocmd(sequence);
    api_free_string(sequence);
  }
}
bool native_is_autocmd_blocked(void)
  FUNC_ATTR_PURE FUNC_ATTR_WARN_UNUSED_RESULT
{
  return autocmd_blocked != 0;
}
char *native_au_event_disable(char *what)
{
  size_t p_ei_len = strlen(p_ei);
  char *save_ei = xmemdupz(p_ei, p_ei_len);
  char *new_ei = xstrnsave(p_ei, p_ei_len + strlen(what));
  if (*what == ',' && *p_ei == NUL) {
    STRCPY(new_ei, what + 1);
  } else {
    STRCPY(new_ei + p_ei_len, what);
  }
  set_option_direct(kOptEventignore, CSTR_AS_OPTVAL(new_ei), 0, SID_NONE);
  xfree(new_ei);
  return save_ei;
}
void native_au_event_restore(char *old_ei)
{
  if (old_ei != NULL) {
    set_option_direct(kOptEventignore, CSTR_AS_OPTVAL(old_ei), 0, SID_NONE);
    xfree(old_ei);
  }
}
int native_do_doautocmd(char *arg_start, bool do_msg, bool *did_something)
{
  char *arg = arg_start;
  int nothing_done = true;

  if (did_something != NULL) {
    *did_something = false;
  }

  // Check for a legal group name.  If not, use AUGROUP_ALL.
  int group = native_arg_augroup_get(&arg);

  if (*arg == '*') {
    emsg(_("E217: Can't execute autocommands for ALL events"));
    return FAIL;
  }

  // Scan over the events.
  // If we find an illegal name, return here, don't do anything.
  char *fname = native_arg_event_skip(arg, group != AUGROUP_ALL);
  if (fname == NULL) {
    return FAIL;
  }

  fname = skipwhite(fname);

  // Loop over the events.
  while (*arg && !ends_excmd(*arg) && !ascii_iswhite(*arg)) {
    if (apply_autocmds_group(event_name2nr(arg, &arg), fname, NULL, true, group,
                             curbuf, NULL, NULL)) {
      nothing_done = false;
    }
  }

  if (nothing_done && do_msg && !aborting()) {
    smsg(0, _("No matching autocommands: %s"), arg_start);
  }
  if (did_something != NULL) {
    *did_something = !nothing_done;
  }

  return aborting() ? FAIL : OK;
}
static int native_arg_augroup_get(char **argp)
{
  char *p;
  char *arg = *argp;

  for (p = arg; *p && !ascii_iswhite(*p) && *p != '|'; p++) {}
  if (p <= arg) {
    return AUGROUP_ALL;
  }

  char *group_name = xmemdupz(arg, (size_t)(p - arg));
  int group = augroup_find(group_name);
  if (group == AUGROUP_ERROR) {
    group = AUGROUP_ALL;  // no match, use all groups
  } else {
    *argp = skipwhite(p);  // match, skip over group name
  }
  xfree(group_name);
  return group;
}
static char *native_arg_event_skip(char *arg, bool have_group)
{
  char *pat;
  char *p;

  if (*arg == '*') {
    if (arg[1] && !ascii_iswhite(arg[1])) {
      semsg(_("E215: Illegal character after *: %s"), arg);
      return NULL;
    }
    pat = arg + 1;
  } else {
    for (pat = arg; *pat && *pat != '|' && !ascii_iswhite(*pat); pat = p) {
      if ((int)event_name2nr(pat, &p) >= NUM_EVENTS) {
        if (have_group) {
          semsg(_("E216: No such event: %s"), pat);
        } else {
          semsg(_("E216: No such group or event: %s"), pat);
        }
        return NULL;
      }
    }
  }
  return pat;
}
#undef autocmds
#undef autocmd_blocked
#undef termresponse_changed
#undef did_cursorhold
#undef reg_recording
#undef typebuf
#undef p_ei
#undef get_real_state
#undef ins_compl_active
#undef aborting
#undef should_abort
#undef apply_autocmds_group
#undef get_vim_var_str
#undef do_termresponse_autocmd
#undef set_option_direct
#undef smsg
#undef emsg
Array reovim_autocmd_dispatch_fixture(int rust,int op,const char *input,int number,int variant){
 trace=(Array)ARRAY_DICT_INIT;fixture_calls=0;fixture_variant=variant;memset(fixture_commands,0,sizeof(fixture_commands));
 fixture_commands[EVENT_CURSORHOLD].size=variant%2;fixture_commands[EVENT_CURSORHOLDI].size=variant%3;fixture_commands[EVENT_TERMRESPONSE].size=variant%2;
 fixture_blocked=number;fixture_changed=variant%2!=0;fixture_hold=variant==2;fixture_recording=variant==3?97:0;fixture_type_length=variant==4?1:0;fixture_typebuf.tb_len=fixture_type_length;fixture_completion=variant==5;
 fixture_state=variant==0||variant==6?MODE_NORMAL_BUSY:variant==7?0:MODE_INSERT;fixture_ignore=xstrdup(variant%2?"BufEnter,User":"");
 ReovimAutocmdRegistryHost r=reovim_autocmd_registry_host;r.commands=fixture_commands;
 ReovimAutocmdMetadataHost m=reovim_autocmd_metadata_host;m.ignored=&fixture_ignore;
 ReovimAutocmdGroupHost g=reovim_autocmd_group_host;g.registry=&r;g.metadata=&m;
 ReovimAutocmdDispatchHost h=reovim_autocmd_dispatch_host;h.groups=&g;h.blocked=&fixture_blocked;h.response_changed=&fixture_changed;h.did_hold=&fixture_hold;h.recording=&fixture_recording;h.type_length=&fixture_type_length;
 h.apply=fixture_apply;h.should_abort=fixture_should_abort;h.aborting=fixture_aborting;h.state=fixture_get_state;h.completing=fixture_completing;h.response=fixture_response;h.termresponse=fixture_termresponse;h.set_ignore=fixture_set_ignore;h.message=fixture_message;
 int result=-99,retval=number;bool did=true;char *copy=xstrdup(input),*old=NULL;exarg_T eap={0};
 if(op==0)result=rust?reovim_autocmd_has_event(EVENT_CURSORHOLD,&h):native_has_event(EVENT_CURSORHOLD);
 else if(op==1)result=rust?reovim_autocmd_has_cursorhold(&h):native_has_cursorhold();
 else if(op==2)result=rust?reovim_autocmd_trigger_cursorhold(&h):native_trigger_cursorhold();
 else if(op==3){if(rust)reovim_autocmd_block(&h);else native_block_autocmds();}
 else if(op==4){if(rust)reovim_autocmd_unblock(&h);else native_unblock_autocmds();}
 else if(op==5)result=rust?reovim_autocmd_is_blocked(&h):native_is_autocmd_blocked();
 else if(op==6)result=rust?reovim_autocmd_apply(EVENT_USER,copy,NULL,variant%2,curbuf,&h):native_apply_autocmds(EVENT_USER,copy,NULL,variant%2,curbuf);
 else if(op==7)result=rust?reovim_autocmd_apply_exarg(EVENT_USER,copy,copy,variant%2,curbuf,&eap,&h):native_apply_autocmds_exarg(EVENT_USER,copy,copy,variant%2,curbuf,&eap);
 else if(op==8)result=rust?reovim_autocmd_apply_retval(EVENT_USER,copy,NULL,variant%2,curbuf,&retval,&h):native_apply_autocmds_retval(EVENT_USER,copy,NULL,variant%2,curbuf,&retval);
 else if(op==9)old=rust?reovim_autocmd_disable_event(copy,&h):native_au_event_disable(copy);
 else if(op==10){old=variant%2?xstrdup(input):NULL;if(rust)reovim_autocmd_restore_event(old,&h);else native_au_event_restore(old);old=NULL;}
 else if(op==11)result=rust?reovim_autocmd_do(copy,number!=0,variant==7?NULL:&did,&h):native_do_doautocmd(copy,number!=0,variant==7?NULL:&did);
 Array a=ARRAY_DICT_INIT;ADD(a,INTEGER_OBJ(result));ADD(a,INTEGER_OBJ(retval));ADD(a,BOOLEAN_OBJ(did));ADD(a,INTEGER_OBJ(fixture_blocked));ADD(a,BOOLEAN_OBJ(fixture_changed));ADD(a,STRING_OBJ(cstr_to_string(fixture_ignore)));ADD(a,STRING_OBJ(cstr_to_string(old)));ADD(a,ARRAY_OBJ(trace));trace=(Array)ARRAY_DICT_INIT;xfree(old);xfree(copy);xfree(fixture_ignore);return a;
}
extern size_t reovim_autocmd_dispatch_layout(size_t*,size_t);int reovim_autocmd_dispatch_native_layout(void){size_t c[]={sizeof(ReovimAutocmdDispatchHost),_Alignof(ReovimAutocmdDispatchHost),offsetof(ReovimAutocmdDispatchHost,apply),offsetof(ReovimAutocmdDispatchHost,should_abort),offsetof(ReovimAutocmdDispatchHost,aborting),offsetof(ReovimAutocmdDispatchHost,state),offsetof(ReovimAutocmdDispatchHost,completing),offsetof(ReovimAutocmdDispatchHost,response),offsetof(ReovimAutocmdDispatchHost,termresponse),offsetof(ReovimAutocmdDispatchHost,set_ignore),offsetof(ReovimAutocmdDispatchHost,message)};size_t r[20];return reovim_autocmd_dispatch_layout(r,20)==20&&!memcmp(c,r,sizeof(c));}

#include "nvim/os/time.h"
static bool gate_C(int event,const ReovimAutocmdDispatchHost*h){(void)h;return native_has_event(event);}
static bool gate_R(int event,const ReovimAutocmdDispatchHost*h){return reovim_autocmd_has_event(event,h);}
static bool do_C(char *input,bool msg,bool *did,const ReovimAutocmdDispatchHost*h){(void)h;return native_do_doautocmd(input,msg,did);}
static bool do_R(char *input,bool msg,bool *did,const ReovimAutocmdDispatchHost*h){return reovim_autocmd_do(input,msg,did,h);}
double round11_dispatch(int rust,int op,int loops,int count,uint64_t*sum){
 memset(fixture_commands,0,sizeof(fixture_commands));fixture_commands[EVENT_USER].size=count;fixture_variant=0;fixture_calls=0;fixture_blocked=0;fixture_ignore=xstrdup("");
 ReovimAutocmdRegistryHost rr=reovim_autocmd_registry_host;rr.commands=fixture_commands;
 ReovimAutocmdMetadataHost m=reovim_autocmd_metadata_host;m.ignored=&fixture_ignore;
 ReovimAutocmdGroupHost g=reovim_autocmd_group_host;g.registry=&rr;g.metadata=&m;
 ReovimAutocmdDispatchHost h=reovim_autocmd_dispatch_host;h.groups=&g;h.apply=fixture_apply;h.aborting=fixture_aborting;h.message=fixture_message;
 bool(*volatile gate)(int,const ReovimAutocmdDispatchHost*)=rust?gate_R:gate_C;
 bool(*volatile run)(char*,bool,bool*,const ReovimAutocmdDispatchHost*)=rust?do_R:do_C;
 char input[256],copy[256];input[0]=0;for(int i=0;i<count;i++)strcat(input,i?",User":"User");size_t len=strlen(input)+1;
 uint64_t q=0,t=os_hrtime();for(int i=0;i<loops;i++){
 if(op==0){q+=gate(EVENT_USER,&h);}else{memcpy(copy,input,len);bool did=false;trace=(Array)ARRAY_DICT_INIT;q+=run(copy,false,&did,&h)+did+trace.size;api_free_array(trace);}
 }double ns=(double)(os_hrtime()-t)/loops;xfree(fixture_ignore);*sum=q;return ns;
}
