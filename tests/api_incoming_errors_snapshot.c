#include <stdint.h>
#include <inttypes.h>
#include "nvim/api/private/helpers.h"
#include "nvim/api/private/validate.h"
#include "nvim/errors.h"
#ifdef REOVIM_RUST_CORE
typedef void reovim_ctx_error_abi(Error *error,int kind,const char *text);
extern reovim_ctx_error_abi reovim_api_indirect_reovim_ctx_error;
#define reovim_ctx_error reovim_api_indirect_reovim_ctx_error
typedef void reovim_lua_conversion_error_abi(Error *error,int kind,const char *text);
extern reovim_lua_conversion_error_abi reovim_api_indirect_reovim_lua_conversion_error;
#define reovim_lua_conversion_error reovim_api_indirect_reovim_lua_conversion_error
typedef void reovim_rpc_error_abi(Error *err,int kind,const char *message);
extern reovim_rpc_error_abi reovim_api_indirect_reovim_rpc_error;
#define reovim_rpc_error reovim_api_indirect_reovim_rpc_error
typedef void reovim_unpacker_error_abi(Error *error, int type, const char *message);
extern reovim_unpacker_error_abi reovim_api_indirect_reovim_unpacker_error;
#define reovim_unpacker_error reovim_api_indirect_reovim_unpacker_error
typedef void reovim_option_api_error_abi(Error *error,const char *message);
extern reovim_option_api_error_abi reovim_api_indirect_reovim_option_api_error;
#define reovim_option_api_error reovim_api_indirect_reovim_option_api_error
typedef void reovim_window_float_error_abi(void *err,bool last);
extern reovim_window_float_error_abi reovim_api_indirect_reovim_window_float_error;
#define reovim_window_float_error reovim_api_indirect_reovim_window_float_error
typedef void reovim_window_switch_error_abi(void *e,int handle);
extern reovim_window_switch_error_abi reovim_api_indirect_reovim_window_switch_error;
#define reovim_window_switch_error reovim_api_indirect_reovim_window_switch_error
typedef void reovim_highlight_id_error_abi(Error *err);
extern reovim_highlight_id_error_abi reovim_api_indirect_reovim_highlight_id_error;
#define reovim_highlight_id_error reovim_api_indirect_reovim_highlight_id_error
typedef void reovim_hl_invalid_attribute_abi(Error *err,Integer id);
extern reovim_hl_invalid_attribute_abi reovim_api_indirect_reovim_hl_invalid_attribute;
#define reovim_hl_invalid_attribute reovim_api_indirect_reovim_hl_invalid_attribute
typedef void reovim_hl_dictionary_error_abi(Error *err,int code,const char *key,const char *text);
extern reovim_hl_dictionary_error_abi reovim_api_indirect_reovim_hl_dictionary_error;
#define reovim_hl_dictionary_error reovim_api_indirect_reovim_hl_dictionary_error
typedef void reovim_lua_type_error_abi(Error *error,ObjectType type,bool table);
extern reovim_lua_type_error_abi reovim_api_indirect_reovim_lua_type_error;
#define reovim_lua_type_error reovim_api_indirect_reovim_lua_type_error
typedef void reovim_lua_key_error_abi(Error *error,const char *key,size_t length);
extern reovim_lua_key_error_abi reovim_api_indirect_reovim_lua_key_error;
#define reovim_lua_key_error reovim_api_indirect_reovim_lua_key_error
typedef void reovim_lua_runtime_error_abi(Error *error,int kind,size_t length,const char *text);
extern reovim_lua_runtime_error_abi reovim_api_indirect_reovim_lua_runtime_error;
#define reovim_lua_runtime_error reovim_api_indirect_reovim_lua_runtime_error
typedef void reovim_lua_argument_conversion_error_abi(Error *error,int argument);
extern reovim_lua_argument_conversion_error_abi reovim_api_indirect_reovim_lua_argument_conversion_error;
#define reovim_lua_argument_conversion_error reovim_api_indirect_reovim_lua_argument_conversion_error
typedef void reovim_lua_invalid_channel_abi(Error *error,uint64_t channel);
extern reovim_lua_invalid_channel_abi reovim_api_indirect_reovim_lua_invalid_channel;
#define reovim_lua_invalid_channel reovim_api_indirect_reovim_lua_invalid_channel
typedef void reovim_mapping_api_error_abi(Error *error,bool validation,const char *message,const char *argument);
extern reovim_mapping_api_error_abi reovim_api_indirect_reovim_mapping_api_error;
#define reovim_mapping_api_error reovim_api_indirect_reovim_mapping_api_error
typedef void reovim_option_invalid_option_name_abi(Error *error,const char *name);
extern reovim_option_invalid_option_name_abi reovim_api_indirect_reovim_option_invalid_option_name;
#define reovim_option_invalid_option_name reovim_api_indirect_reovim_option_invalid_option_name
typedef void reovim_ui_invalid_grid_abi(Error *err, int64_t handle);
extern reovim_ui_invalid_grid_abi reovim_api_indirect_reovim_ui_invalid_grid;
#define reovim_ui_invalid_grid reovim_api_indirect_reovim_ui_invalid_grid
typedef void reovim_ui_client_request_error_abi(Error *error);
extern reovim_ui_client_request_error_abi reovim_api_indirect_reovim_ui_client_request_error;
#define reovim_ui_client_request_error reovim_api_indirect_reovim_ui_client_request_error
typedef void reovim_xdiff_error_abi(Error *error,int type,const char *text);
extern reovim_xdiff_error_abi reovim_api_indirect_reovim_xdiff_error;
#define reovim_xdiff_error reovim_api_indirect_reovim_xdiff_error
typedef void reovim_xdiff_hunk_error_abi(Error *error,const char *text);
extern reovim_xdiff_hunk_error_abi reovim_api_indirect_reovim_xdiff_hunk_error;
#define reovim_xdiff_hunk_error reovim_api_indirect_reovim_xdiff_hunk_error
#else
static void reovim_ctx_error(Error *error,int kind,const char *text) { api_set_error(error,kind,"%s",text); }
static void reovim_lua_conversion_error(Error *error,int kind,const char *text) { api_set_error(error,kind,"%s",text); }
static void reovim_rpc_error(Error *err,int kind,const char *message) { api_set_error(err,(ErrorType)kind,"%s",message); }
static void reovim_unpacker_error(Error *error, int type, const char *message)
{
  api_set_error(error, (ErrorType)type, "%s", message);
}
static void reovim_option_api_error(Error *error,const char *message) { api_set_error(error,kErrorTypeException,"%s",message); }
static void reovim_window_float_error(void *err,bool last) { api_set_error(err,kErrorTypeException,"%s",last ? "Cannot change last window into float" : e_cmdwin); }
static void reovim_window_switch_error(void *e,int handle) { api_set_error(e,kErrorTypeException,"Failed to switch to window %d",handle); }
static void reovim_highlight_id_error(Error *err) { api_set_error(err, kErrorTypeValidation, "%s", "Highlight id out of bounds"); }
static void reovim_hl_invalid_attribute(Error *err,Integer id)
{ api_set_error(err,kErrorTypeException,"Invalid attribute id: %" PRId64,id); }
static void reovim_hl_dictionary_error(Error *err,int code,const char *key,const char *text)
{
 switch(code) {
 case 0: api_err_invalid(err,"highlight color",text,0,true);break;
 case 1: api_err_exp(err,key,"String or Integer",NULL);break;
 case 2: api_err_invalid(err,"blend","out of range",0,false);break;
 case 3: api_set_error(err,kErrorTypeValidation,"Invalid Key: '%s'",key);break;
 }
}
static void reovim_lua_type_error(Error *error,ObjectType type,bool table) {
 if (table) { api_set_error(error,kErrorTypeValidation,"Expected %s-like Lua table",api_typename(type)); }
 else { api_set_error(error,kErrorTypeValidation,"Expected Lua %s",type==kObjectTypeFloat?"number":"table"); }
}
static void reovim_lua_key_error(Error *error,const char *key,size_t length) { api_set_error(error,kErrorTypeValidation,"invalid key: %.*s",(int)length,key); }
static void reovim_lua_runtime_error(Error *error,int kind,size_t length,const char *text) { api_set_error(error,kind,"Lua: %.*s",(int)length,text); }
static void reovim_lua_argument_conversion_error(Error *error,int argument) { api_set_error(error,kErrorTypeException,"error converting argument %d",argument); }
static void reovim_lua_invalid_channel(Error *error,uint64_t channel) { api_set_error(error,kErrorTypeValidation,"Invalid channel: %" PRIu64,channel); }
static void reovim_mapping_api_error(Error *error,bool validation,const char *message,const char *argument)
{ api_set_error(error,validation ? kErrorTypeValidation : kErrorTypeException,message,argument); }
static void reovim_option_invalid_option_name(Error *error,const char *name) { api_err_invalid(error,"option (not found)",name,0,true); }
static void reovim_ui_invalid_grid(Error *err, int64_t handle) { api_err_invalid(err, "window handle", NULL, handle, false); }
static void reovim_ui_client_request_error(Error *error) {api_set_error(error,kErrorTypeValidation,"'redraw' cannot be sent as a request");}
static void reovim_xdiff_error(Error *error,int type,const char *text) { api_set_error(error,(ErrorType)type,"%s",text); }
static void reovim_xdiff_hunk_error(Error *error,const char *text) { api_set_error(error,kErrorTypeException,"on_hunk: %s",text); }
#endif
void reovim_incoming_error_snapshot(int which,int variant,const char *text,size_t length,Error *error) {
 *error=(Error)ERROR_INIT;
 switch(which) {
 case 0: reovim_ctx_error(error,variant%2,text);break;
 case 1: reovim_lua_conversion_error(error,variant%2,text);break;
 case 2: reovim_rpc_error(error,variant%2,text);break;
 case 3: reovim_unpacker_error(error,variant%2,text);break;
 case 4: reovim_option_api_error(error,text);break;
 case 5: reovim_window_float_error(error,variant%2);break;
 case 6: reovim_window_switch_error(error,variant==0?INT32_MIN:variant==1?INT32_MAX:variant);break;
 case 7: reovim_highlight_id_error(error);break;
 case 8: reovim_hl_invalid_attribute(error,variant==0?INT64_MIN:variant==1?INT64_MAX:variant);break;
 case 9: reovim_hl_dictionary_error(error,variant%4,text,text);break;
 case 10: reovim_lua_type_error(error,variant,variant%2);break;
 case 11: reovim_lua_key_error(error,text,length);break;
 case 12: reovim_lua_runtime_error(error,variant%2,length,text);break;
 case 13: reovim_lua_argument_conversion_error(error,variant==0?INT32_MIN:variant==1?INT32_MAX:variant);break;
 case 14: reovim_lua_invalid_channel(error,variant==0?UINT64_MAX:(uint64_t)variant);break;
 case 15: reovim_mapping_api_error(error,variant%2,"prefix %s",text);break;
 case 16: reovim_option_invalid_option_name(error,text);break;
 case 17: reovim_ui_invalid_grid(error,variant==0?INT64_MIN:variant==1?INT64_MAX:variant);break;
 case 19: reovim_xdiff_error(error,variant%2,text);break;
 case 20: reovim_xdiff_hunk_error(error,text);break;
 case 18: reovim_ui_client_request_error(error);break;
 }
}
void reovim_incoming_error_release(Error *error) {api_clear_error(error);}
