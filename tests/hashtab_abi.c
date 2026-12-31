// Prepended to this driver: the real upstream types and C lookup implementation.
#include <assert.h>
#include <stdlib.h>

extern hashitem_T *reovim_hash_lookup(hashitem_T *, size_t, const char *, size_t, hash_T,
                                    const char *);
extern hashitem_T *reovim_hash_find(hashitem_T *, size_t, const char *, const char *);
extern hashitem_T *reovim_hash_find_len(hashitem_T *, size_t, const char *, size_t,
                                      const char *);
extern void reovim_hash_init(hashtab_T *);
extern void reovim_hash_add_item(hashtab_T *, hashitem_T *, const char *, hash_T);
extern void reovim_hash_remove(hashtab_T *, hashitem_T *, const char *);
extern void reovim_hash_lock(hashtab_T *);
extern void reovim_hash_unlock(hashtab_T *);

static size_t checks;

static hashitem_T *compare(hashtab_T *table, const char *key, size_t len, int terminated)
{
  hash_T hash = hash_hash_len(key, len);
  hashitem_T *expected = hash_lookup(table, key, len, hash);
  assert(expected == reovim_hash_lookup(table->ht_array, table->ht_mask,
                                        key, len, hash, HI_KEY_REMOVED));
  assert(hash_find_len(table, key, len)
         == reovim_hash_find_len(table->ht_array, table->ht_mask,
                                 key, len, HI_KEY_REMOVED));
  checks += 2;
  if (terminated) {
    assert(hash_find(table, key)
           == reovim_hash_find(table->ht_array, table->ht_mask, key, HI_KEY_REMOVED));
    checks++;
  }
  return expected;
}

static void insert(hashtab_T *table, const char *key)
{
  hashitem_T *item = compare(table, key, strlen(key), 1);
  item->hi_hash = hash_hash(key);
  item->hi_key = (char *)key;
}

static void compare_state(const hashtab_T *left, const hashtab_T *right)
{
  assert(left->ht_mask == right->ht_mask);
  assert(left->ht_used == right->ht_used);
  assert(left->ht_filled == right->ht_filled);
  assert(left->ht_changed == right->ht_changed);
  assert(left->ht_locked == right->ht_locked);
  assert(left->ht_array == left->ht_smallarray);
  assert(right->ht_array == right->ht_smallarray);
  for (size_t i = 0; i < HT_INIT_SIZE; i++) {
    assert(left->ht_array[i].hi_hash == right->ht_array[i].hi_hash);
    assert(left->ht_array[i].hi_key == right->ht_array[i].hi_key);
  }
}

static void check_mutations(void)
{
  char *keys[] = {"", "a", "ab", "abc", "Az", "B\025", "한글🙂", "long_dictionary_key"};
  for (size_t cycle = 0; cycle < 1000; cycle++) {
    hashtab_T c_table, rust_table;
    memset(&c_table, 0xa5, sizeof(c_table));
    memset(&rust_table, 0xa5, sizeof(rust_table));
    hash_init(&c_table);
    reovim_hash_init(&rust_table);
    compare_state(&c_table, &rust_table);
    hash_lock(&c_table);
    reovim_hash_lock(&rust_table);
    hash_lock(&c_table);
    reovim_hash_lock(&rust_table);
    compare_state(&c_table, &rust_table);
    for (size_t i = 0; i < 8; i++) {
      size_t k = (cycle + i) % 8;
      hashitem_T *c_item = hash_find(&c_table, keys[k]);
      hashitem_T *rust_item = reovim_hash_find(rust_table.ht_array, rust_table.ht_mask,
                                              keys[k], HI_KEY_REMOVED);
      hash_add_item(&c_table, c_item, keys[k], hash_hash(keys[k]));
      reovim_hash_add_item(&rust_table, rust_item, keys[k], hash_hash(keys[k]));
      compare_state(&c_table, &rust_table);
    }
    for (size_t i = 0; i < 8; i += 2) {
      hash_remove(&c_table, hash_find(&c_table, keys[i]));
      reovim_hash_remove(&rust_table, reovim_hash_find(rust_table.ht_array,
                          rust_table.ht_mask, keys[i], HI_KEY_REMOVED), HI_KEY_REMOVED);
      compare_state(&c_table, &rust_table);
      hash_add_item(&c_table, hash_find(&c_table, keys[i]), keys[i], hash_hash(keys[i]));
      reovim_hash_add_item(&rust_table, reovim_hash_find(rust_table.ht_array,
                          rust_table.ht_mask, keys[i], HI_KEY_REMOVED), keys[i], hash_hash(keys[i]));
      compare_state(&c_table, &rust_table);
    }
    hash_unlock(&c_table);
    reovim_hash_unlock(&rust_table);
    compare_state(&c_table, &rust_table);
    hash_unlock(&c_table);
    reovim_hash_unlock(&rust_table);
    compare_state(&c_table, &rust_table);
  }
  puts("1000 C/Rust table mutation sequences passed");
}

int main(void)
{
  check_mutations();
  hashtab_T table = {0};
  table.ht_mask = 15;
  table.ht_array = table.ht_smallarray;
  insert(&table, "");
  insert(&table, "a");
  insert(&table, "ab");
  insert(&table, "abc");
  const char no_terminator[] = {'a', 'b'};
  assert(strcmp(compare(&table, no_terminator, sizeof(no_terminator), 0)->hi_key, "ab") == 0);
  const char embedded_nul[] = {'a', 0, 'z'};
  compare(&table, embedded_nul, sizeof(embedded_nul), 0);

  // Different keys with exactly equal hashes must survive a tombstone in front.
  assert(hash_hash("Az") == hash_hash("B\025"));
  insert(&table, "Az");
  insert(&table, "B\025");
  hashitem_T *deleted = compare(&table, "Az", 2, 1);
  deleted->hi_key = HI_KEY_REMOVED;
  assert(compare(&table, "B\025", 2, 1)->hi_key != HI_KEY_REMOVED);
  assert(compare(&table, "Az", 2, 1) == deleted);
  insert(&table, "Az");

  uint32_t random = 123456789;
  char keys[192][48];
  for (size_t k = 0; k < 192; k++) {
    size_t len = k % 47 + 1;
    for (size_t i = 0; i < len; i++) {
      random = random * 1664525u + 1013904223u;
      keys[k][i] = (char)((random >> 24) % 255 + 1);
    }
    keys[k][len] = 0;
  }

  for (size_t capacity = 16; capacity <= 1024; capacity *= 2) {
    hashitem_T *slots = calloc(capacity, sizeof(*slots));
    assert(slots != NULL);
    table.ht_array = slots;
    table.ht_mask = capacity - 1;
    size_t live = 0;
    for (size_t trial = 0; trial < 20000; trial++) {
      random = random * 1664525u + 1013904223u;
      char *key = keys[(random >> 16) % 192];
      hashitem_T *item = compare(&table, key, strlen(key), 1);
      int present = item->hi_key != NULL && item->hi_key != HI_KEY_REMOVED;
      if (present && (random & 3) == 0) {
        item->hi_key = HI_KEY_REMOVED;
        live--;
      } else if (!present && (random & 3) != 0 && live < capacity / 2) {
        // Keep at least one NULL slot: upstream resizing normally guarantees it.
        size_t nulls = 0;
        for (size_t i = 0; i < capacity; i++) nulls += slots[i].hi_key == NULL;
        if (item->hi_key == HI_KEY_REMOVED || nulls > 1) {
          item->hi_key = key;
          item->hi_hash = hash_hash(key);
          live++;
        }
      }
      compare(&table, key, strlen(key) / 2, 0);
    }
    free(slots);
  }
  printf("%zu C/Rust dictionary slot comparisons passed\n", checks);
  return 0;
}
