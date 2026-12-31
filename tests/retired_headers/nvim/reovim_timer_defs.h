#pragma once
#include "nvim/reovim_evaluator_defs.h"
typedef void (*ReovimTimeCallback)(void *,void *);
typedef struct ReovimTimerHost {
 const ReovimEvaluatorHost *evaluator;
 void *map;
 uint64_t *next_id;
 size_t size,offsets[9],watcher_offsets[2];
 int *did_emsg;
 const int *called_emsg;
 const bool *thrown;
 bool (*pressed)(void);
 void (*set_pressed)(bool),(*discard_exception)(void);
 void (*initialize)(void *,void *);
 void *(*new_queue)(void);
 void (*free_queue)(void *);
 void (*start)(void *,ReovimTimeCallback,uint64_t,uint64_t);
 void (*stop)(void *),(*close)(void *,ReovimTimeCallback);
 ReovimTimeCallback due,closed;
} ReovimTimerHost;
extern const ReovimTimerHost reovim_timer_host;
extern timer_T *reovim_timer_find(const ReovimTimerHost *host, varnumber_T xx);
extern void reovim_timer_info(const ReovimTimerHost *host, typval_T *rettv, timer_T *timer);
extern void reovim_timer_info_all(const ReovimTimerHost *host, typval_T *rettv);
extern void reovim_timer_decref(const ReovimTimerHost *host, timer_T *timer);
extern void reovim_timer_stop(const ReovimTimerHost *host, timer_T *timer);
extern void reovim_timer_closed(const ReovimTimerHost *host, TimeWatcher *tw, void *data);
extern uint64_t reovim_timer_start(const ReovimTimerHost *host, const int64_t timeout, const int repeat_count, const Callback *const callback);
extern void reovim_timer_due(const ReovimTimerHost *host, TimeWatcher *tw, void *data);
extern void reovim_timer_stop_all(const ReovimTimerHost *host);
extern void reovim_timer_teardown(const ReovimTimerHost *host);

extern void reovim_f_timer_info(const ReovimTimerHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_timer_pause(const ReovimTimerHost *host, typval_T *argvars, typval_T *unused);

extern void reovim_f_timer_start(const ReovimTimerHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_timer_stop(const ReovimTimerHost *host, typval_T *argvars, typval_T *rettv);

extern void reovim_f_timer_stopall(const ReovimTimerHost *host, typval_T *argvars, typval_T *unused);
