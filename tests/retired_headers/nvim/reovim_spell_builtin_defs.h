#pragma once
#include "nvim/reovim_evaluator_defs.h"
#include "nvim/highlight_defs.h"
#include "nvim/spell.h"
typedef struct ReovimSpellBuiltinHost {
 const struct ReovimCursorHost *cursor_owner;
 const ReovimEvaluatorHost *evaluator;
 win_T *const *window;
 buf_T *const *buffer;
 size_t offsets[5];
 int attributes[5],forward,all_words;
} ReovimSpellBuiltinHost;
extern const ReovimSpellBuiltinHost reovim_spell_builtin_host;
extern void reovim_f_soundfold(const ReovimSpellBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_spellbadword(const ReovimSpellBuiltinHost *,typval_T *,typval_T *);
extern void reovim_f_spellsuggest(const ReovimSpellBuiltinHost *,typval_T *,typval_T *);
