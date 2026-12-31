#include <assert.h>
#include <stdint.h>
#include "nvim/api/private/converter.h"
#include "nvim/api/private/helpers.h"
#include "nvim/eval/typval_defs.h"
#include "nvim/os/time.h"
extern typval_T *eval_expr(char *, void *);
extern void tv_free(typval_T *);
static uint64_t digest(Object o) {
  uint64_t sum = o.type;
  if (o.type == kObjectTypeInteger) sum += (uint64_t)o.data.integer;
  else if (o.type == kObjectTypeString) {
    for (size_t i = 0; i < o.data.string.size; i++) sum = sum * 31 + (unsigned char)o.data.string.data[i];
  } else if (o.type == kObjectTypeArray) {
    for (size_t i = 0; i < o.data.array.size; i++) sum = sum * 31 + digest(o.data.array.items[i]);
  } else if (o.type == kObjectTypeDict) {
    for (size_t i = 0; i < o.data.dict.size; i++) {
      KeyValuePair item = o.data.dict.items[i];
      // Order independent because dictionary iteration ordering is implementation-defined.
      uint64_t key = 0;
      for (size_t j = 0; j < item.key.size; j++) key = key * 31 + (unsigned char)item.key.data[j];
      sum += key ^ digest(item.value);
    }
  }
  return sum;
}
// Parse once outside timing. Call the actual exported converter/free functions.
double api_container_focus_bench(char *expr, int loops, uint64_t *checksum) {
  typval_T *tv = eval_expr(expr, NULL); assert(tv && loops > 0);
  uint64_t sum = 0, expected = 0, start = os_hrtime();
  for (int i = 0; i < loops; i++) {
    Object value = vim_to_object(tv, NULL, false);
    uint64_t current = digest(value);
    if (i == 0) expected = current;
    assert(current == expected);
    sum += current;
    api_free_object(value);
  }
  double ns = (double)(os_hrtime() - start) / loops;
  tv_free(tv); *checksum = sum; return ns;
}
