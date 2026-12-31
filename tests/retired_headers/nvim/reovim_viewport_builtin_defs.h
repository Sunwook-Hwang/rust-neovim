#pragma once
typedef struct ReovimPositionHost ReovimPositionHost;
extern const ReovimPositionHost reovim_position_host;
typedef struct ReovimViewportBuiltinHost {
 const ReovimEvaluatorHost *evaluator;const ReovimPositionHost *position;win_T *const *window;
 size_t buffer_number_offset;
} ReovimViewportBuiltinHost;
