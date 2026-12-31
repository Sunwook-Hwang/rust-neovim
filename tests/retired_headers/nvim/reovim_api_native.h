#pragma once
#include "nvim/api/private/helpers.h"
#include "nvim/api/private/converter.h"
extern Array reovim_api_string_to_array_native(String,bool,Arena *);
extern void reovim_api_api_free_object_native(Object);
extern void reovim_api_api_free_dict_native(Dict);
extern void reovim_api_api_clear_error_native(Error *);
extern Object reovim_api_api_metadata_native(void);
extern Array reovim_api_copy_array_native(Array,Arena *);
extern Dict reovim_api_copy_dict_native(Dict,Arena *);
extern Object reovim_api_copy_object_native(Object,Arena *);
extern Object reovim_api_vim_to_object_native(typval_T *,Arena *,bool);
extern void reovim_api_object_to_vim_native(Object,typval_T *,Error *);
extern void reovim_api_object_to_vim_take_luaref_native(Object *,typval_T *,bool,Error *);
