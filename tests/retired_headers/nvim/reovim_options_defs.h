#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include "nvim/reovim_window_defs.h"
typedef struct ReovimIndentHost ReovimIndentHost;
extern const ReovimIndentHost reovim_indent_host;
#include "nvim/option_defs.h"
#include "nvim/reovim_regex_defs.h"
typedef struct ReovimMbyteHost ReovimMbyteHost;
extern const ReovimMbyteHost reovim_mbyte_host;
#include "nvim/mbyte.h"
typedef struct { int64_t first, last; char width; } ReovimCellInterval;
typedef struct {
  const uint8_t *chartab;
  const ReovimCellInterval *intervals;
  size_t count;
  bool ambiguous, emoji;
} ReovimWidthOptions;
#include "nvim/fuzzy.h"
typedef struct ReovimScreenHost ReovimScreenHost;
extern const ReovimScreenHost reovim_screen_host;
#ifndef REOVIM_FWD_DECOR_PROVIDER_HOST
#define REOVIM_FWD_DECOR_PROVIDER_HOST
typedef struct ReovimDecorProviderHost ReovimDecorProviderHost;
extern const ReovimDecorProviderHost reovim_decor_provider_host;
#endif
typedef struct ReovimDecorProviderHost ReovimDecorProviderHost;
typedef struct ReovimHighlightGroupHost ReovimHighlightGroupHost;
extern const ReovimDecorProviderHost reovim_decor_provider_host;
extern const ReovimHighlightGroupHost reovim_highlight_group_host;
#include "nvim/highlight_defs.h"
typedef struct ReovimKeyHost ReovimKeyHost;
extern const ReovimKeyHost reovim_key_host;
typedef struct ReovimOptionCompletionState ReovimOptionCompletionState;
typedef struct ReovimDependentOptionField ReovimDependentOptionField;
typedef struct ReovimBufferOptionOperation ReovimBufferOptionOperation;
typedef struct ReovimCompletionRuntime ReovimCompletionRuntime;
typedef struct ReovimGenericCompletion ReovimGenericCompletion;
typedef Dict ReovimApiDict;

struct ReovimOptionCompletionState {
 int *index,*start_column,*flags;
 bool *append;
 char *name;
};
const ReovimOptionCompletionState *reovim_option_completion_state(void);

int *reovim_completion_selector(int selector);

struct ReovimDependentOptionField {
 size_t value,saved,size;
 void *global,*saved_global;
};
const ReovimDependentOptionField *reovim_dependent_option_fields(int kind);
int *reovim_dependent_option_indices(int kind);
char **reovim_paste_strings(int saved);

void *reovim_cmdline_current(void);
int *reovim_cmdline_new_position(void);
bool reovim_cmdline_color(void *);
void reovim_cmdline_show(void *);
void reovim_cmdline_block_show(void);
void reovim_cmdline_changed_event(int);

void reovim_option_defaults(int);

char **reovim_option_terminal_name(int);

#include "nvim/popupmenu.h"
struct ReovimCompletionRuntime {
 pumitem_T **matches;
 int *size,*selected,*column;
 bool *show_tail,*may_expand;
 const bool *want_active;
 const int *want_item;
 int *search_first;
};
const ReovimCompletionRuntime *reovim_completion_runtime(void);
bool reovim_completion_use_popup(bool);
void reovim_completion_wildcard_context(void *,const char *,bool,void *,int *);
char *reovim_completion_add_star(char *,size_t,int);

typedef struct ReovimSyntaxHost ReovimSyntaxHost;
extern const ReovimSyntaxHost reovim_syntax_host;
void reovim_completion_initialize(void *);

#include "nvim/reovim_search_defs.h"

struct ReovimGenericCompletion {
 int context;
 CompleteListItemGetter callback;
 int ignore_case,escaped;
};
const ReovimGenericCompletion *reovim_completion_generics(size_t *);


const pos_T *reovim_completion_search_origin(void);

void reovim_cmdline_special_ui(int,bool,int);

int *reovim_cmdline_edit_key(void);

void reovim_search_parse_initialize(void *,char *);
int reovim_search_parse_modifiers(void *,const char **,void *,bool);
int reovim_search_parse_address(void *,const char **,bool);
const size_t *reovim_search_incstate_fields(void);

const size_t *reovim_search_view_fields(void);

#include "nvim/reovim_expression_defs.h"
char *reovim_completion_original_line(void);

typedef struct ReovimOptionFoldField { int index;size_t offset; } ReovimOptionFoldField;

struct ReovimBufferOptionOperation { int kind,index;size_t offset,size;const void *source;int64_t constant; };
const ReovimBufferOptionOperation *reovim_buffer_option_operations(size_t *);
void reovim_buffer_option_callback(int,void *);

#include "nvim/reovim_evaluator_defs.h"
#include "nvim/memory_defs.h"
const size_t *reovim_command_state_fields(void);

const size_t *reovim_preview_undo_fields(void);

char **reovim_completion_original_slot(void);

int *reovim_cmdpreview_buffer_number(void);

const size_t *reovim_cmdpreview_state_layout(void);
int reovim_cmdpreview_namespace(void);

const size_t *reovim_cmdpreview_dispatch_layout(void);
int *reovim_cmdpreview_namespace_slot(void);

unsigned *reovim_cmdline_prompt_sequence(void);

Array *reovim_cmdline_block(void);

#include "nvim/viml/parser/expressions.h"

unsigned *reovim_cmdline_color_previous_prompt(void);
int *reovim_cmdline_color_previous_errors(void);
bool *reovim_cmdline_color_interrupted(void);
int reovim_cmdline_color_error_limit(void);


typedef struct ReovimStatusHost ReovimStatusHost;
extern const ReovimStatusHost reovim_status_host;
int *reovim_completion_first_match(void);

typedef struct ReovimCommandContextRule { int action,context; } ReovimCommandContextRule;

const size_t *reovim_cmdline_execute_layout(void);
void reovim_cmdline_execute_command(void);
void reovim_cmdline_init_search(void *);
void reovim_cmdline_leave_pre(int,int);

typedef struct ReovimCommandKeyRule { int key,action; } ReovimCommandKeyRule;

int *reovim_cmdline_level(void);
const size_t *reovim_cmdline_enter_layout(void);
void reovim_cmdline_state_enter(void *);
void reovim_cmdline_ui_hide(bool);

void reovim_cmdwin_trigger_event(int,bool);
const char *reovim_option_private_preview_window_error(void);
const char *reovim_option_private_modeline_error(void);
const char *reovim_option_private_modeline_expression_error(void);
const char *reovim_option_private_quickfix_min_error(void);
const char *reovim_option_private_quickfix_max_error(void);
const char *reovim_option_private_number_required_error(void);
const char *reovim_option_private_cmdwin_changed_error(void);

typedef struct ReovimOptionHost {
 const ReovimWindowHost *windows;

 char *empty;
 const char *invalid_argument, *status_keys;


char *breakat_flags;

bool *keymodel_start;

const bool *preview_active;
const char *highlight_initial;

const char *unsupported_option;

const char *percent_error;

char **fileformats;

const int *magic_override;

const int *state;
const int64_t *global_scrolloff;
bool *tabline_redraw;


const char *modifiable_error;

const char *leadtab_error;

char *name_buffer;

OptInt *insert_mode_global;
OptInt *search_mode_global;



char *io_buffer;

char **window_border;
char **popup_border;

const char *sandbox_error;

const ReovimHighlightGroupHost *highlight_groups;

const char *positive_error;
const char *height_error;
const char *width_error;
const char *scroll_error;

const ReovimKeyHost *keys;
OptInt *wild_character;
OptInt *wild_character_mapping;

char **winbar_global;
const char *secure_error;
const char *unknown_option_error;
const sctx_T *current_context;

const int *arabic_shape;
const int *terminal_bidi;

const char *short_message_abbreviations;
const unsigned *wildoption_flags;
const int *fuzzy_blocked_contexts;
const int *completion_contexts;
const int *completion_commands;
const ReovimRegexHost *regex;
const int *file_ignore_case;
const ReovimMbyteHost *mbyte;


const size_t *cmdline_offsets;
const int *cmdline_stars;
const bool *cmdline_silent;
const int *cmdline_window_type;
const int *cmdline_window_level;
const int *text_lock;
const int *all_buffer_lock;
const char *locked_buffer_error;
const char *locked_all_buffer_error;
const bool *key_typed;
const bool *exmode_active;
int *message_lines_left;
bool *message_no_more;
bool *skip_redraw;
bool *cmdline_redrawing;
bool *cmdline_was_drawn;
ReovimWidthOptions                   (*unicode_width_options)(void);
uint32_t                   (*unicode_property)(int);
const void *const *option_completion_variables;

const char *option_trailing_error;
const int *wildmenu_enabled;
const int *wild_ignore_case;
const char *completion_too_many;
int *wildmenu_showing;
int *wildmenu_saved_status;
const int *wildmenu_saved_height;
const int *star_literal_contexts;
const ReovimScreenHost *screen;
const ReovimSyntaxHost *completion_syntax;
int *completion_error_off;
int *completion_message_silent;
const int *completion_ignore_case;
const int *completion_smart_case;
const ReovimSearchHost *completion_search;
const int *completion_special_contexts;
const int *completion_search_last;
bool *completion_interrupt;
const int *cmdline_paste_mode;
const bool *cmdline_no_abbreviation;
char *const *cmdline_wildmode;
uint8_t *cmdline_wildmode_flags;
const uint8_t *cmdline_wildmode_values;
const int *completion_command_ids;
bool *completion_message_didany;

const size_t *search_address_offsets;
const int *search_incremental;
const int *search_match_lines;
const int *search_match_end;

bool *search_highlight_match;
const int *search_highlight_option;
const bool *search_highlight_disabled;

const ReovimExpressionHost *completion_expression;
const uint8_t *cmdline_trigger_key;


const int *command_normal_busy;
const int *command_typeahead_length;
bool *command_redirect_off;
bool *command_quit_more;
int *command_did_error;
const int *command_mouse_release_keys;
char *const *command_preview_option;
const ReovimEvaluatorHost *command_evaluator;
const size_t *cmdline_history_layout;
const int *cmdline_history_keys;
int *cmdline_no_mapping;
int *cmdline_allow_keys;
bool *cmdline_error_displayed;
const int *cmdline_delete_keys;
const OptInt *cmdpreview_height;
void *cmdpreview_modifiers;
int *cmdpreview_errors_off;
int *cmdpreview_errors_silent;
const uint8_t *cmdline_color_utf8_lengths;
const uint32_t *completion_argument_flags;
const int *completion_argument_commands;
const ReovimStatusHost *completion_status;
void *completion_message_grid_view;
void *completion_default_grid_view;
const bool *cmdline_register_executing;
bool *cmdline_message_didout;
const char *cmdline_input_options_error;
const garray_T *completion_scripts;
const ReovimCommandContextRule *completion_context_rules;
const int *completion_context_user_commands;
const int *cmdline_execute_keys;
const int *cmdline_key_stuffed;
const int *cmdline_global_busy;
const bool *cmdline_popup_finish;
unsigned char cmdline_escape_option;
const bool *cmdline_rtl;
const ReovimCommandKeyRule *cmdline_key_rules;
int *cmdline_modifier_mask;
const int *cmdline_allow_reverse;
const char *cmdline_recursion_error;
const int *cmdline_enter_constants;
char **cmdline_last_command;
char *const *cmdline_tabline;
bool cmdline_shell_backslashes;
const OptInt *cmdwin_height;

const int *cmdwin_constants;
const struct ReovimOptionLifecycleHost *table;

} ReovimOptionHost;
extern const ReovimOptionHost reovim_option_host;
