static uint32_t seed = 987654321;
static uint32_t random_word(void)
{
  seed = seed * 1664525u + 1013904223u;
  return seed;
}

int main(void)
{
  enum { CAP = 129 };
  schar_T c_chars[CAP], r_chars[CAP], next_chars[CAP];
  sattr_T c_attrs[CAP], r_attrs[CAP], next_attrs[CAP];
  int c_vcols[CAP], r_vcols[CAP], next_vcols[CAP];
  for (size_t trial = 0; trial < 100000; trial++) {
    size_t width = trial % CAP;
    size_t end = random_word() % (width + 1);
    size_t start = random_word() % (end + 1);
    bool force = trial % 5 == 0;
    for (size_t i = 0; i < CAP; i++) {
      c_chars[i] = random_word() % 5 == 0 ? 0 : random_word();
      c_attrs[i] = (int32_t)(random_word() % 16) - 1;
      c_vcols[i] = (int32_t)random_word();
      next_chars[i] = random_word() % 3 == 0 ? 0 : c_chars[i];
      next_attrs[i] = random_word() % 3 == 0 ? 3 : c_attrs[i];
      next_vcols[i] = (int32_t)random_word();
    }
    if (trial % 4 == 0) {
      memcpy(next_chars, c_chars, sizeof(c_chars));
      memcpy(next_attrs, c_attrs, sizeof(c_attrs));
    }
    memcpy(r_chars, c_chars, sizeof(c_chars));
    memcpy(r_attrs, c_attrs, sizeof(c_attrs));
    memcpy(r_vcols, c_vcols, sizeof(c_vcols));
    GridDelta c = c_grid_update(c_chars, c_attrs, c_vcols, width, next_chars, next_attrs,
                               next_vcols, start, end, force);
    GridDelta r = reovim_grid_update(r_chars, r_attrs, r_vcols, width, next_chars, next_attrs,
                                    next_vcols, start, end, force);
    if (c.start != r.start || c.end != r.end || c.clear_next != r.clear_next
        || memcmp(c_chars, r_chars, sizeof(c_chars))
        || memcmp(c_attrs, r_attrs, sizeof(c_attrs))
        || memcmp(c_vcols, r_vcols, sizeof(c_vcols))) {
      fprintf(stderr, "Grid delta mismatch: trial=%zu, width=%zu, start=%zu, end=%zu\n",
              trial, width, start, end);
      return 1;
    }
  }
  puts("100000 C/Rust grid row comparisons passed (cells, attributes, mouse columns, dirty ranges)");
  return 0;
}
