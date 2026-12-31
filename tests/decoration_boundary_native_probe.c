// Direct production decoration traversal; API only supplies initial buffer state.
#include <stdint.h>
#include "nvim/buffer_defs.h"
#include "nvim/decoration.h"
#include "nvim/globals.h"
#include "nvim/memory.h"
#include "nvim/sign_defs.h"

static uint64_t mix(uint64_t value, int64_t next)
{
  return value * UINT64_C(1099511628211) ^ (uint64_t)next;
}

uint64_t decoration_boundary_snapshot(int top, int last, int conceal_level, bool folds)
{
  DecorState state = { 0 };
  OptInt old_conceal = curwin->w_p_cole;
  curwin->w_p_cole = conceal_level;
  uint64_t hash = decor_redraw_reset(curwin, &state);
  for (int row = top; row < last; row++) {
    decor_redraw_line(curwin, row, &state);
    hash = mix(hash, decor_has_more_decorations(&state, row));
    for (int col = 0; col <= 18; col += 2) {
      hash = mix(hash, decor_redraw_col_impl(curwin, col, col, false, &state, 80));
      hash = mix(hash, state.conceal);
      hash = mix(hash, state.conceal_char);
      hash = mix(hash, state.spell);
    }
    hash = mix(hash, decor_conceal_line(curwin, row, false));
    hash = mix(hash, decor_conceal_line(curwin, row, true));
    SignTextAttrs signs[9] = { 0 };
    int line = 0, cursorline = 0, number = 0;
    decor_redraw_signs(curwin, curbuf, row, signs, &line, &cursorline, &number);
    hash = mix(hash, line); hash = mix(hash, cursorline); hash = mix(hash, number);
    for (int i = 0; i < 9; i++) {
      hash = mix(hash, signs[i].hl_id);
      for (int j = 0; j < SIGN_WIDTH; j++) {
        hash = mix(hash, signs[i].text[j]);
      }
    }
    VirtLines lines = { 0 };
    int below = 0;
    hash = mix(hash, decor_virt_lines(curwin, row, row + 3, &below, &lines, folds));
    hash = mix(hash, below); hash = mix(hash, (int64_t)lines.size);
    xfree(lines.items);  // Children remain borrowed decoration storage.
  }
  decor_redraw_reset(curwin, &state);
  decor_state_free(&state);
  curwin->w_p_cole = old_conceal;
  return hash;
}
