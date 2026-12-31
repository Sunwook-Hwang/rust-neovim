/* Dump a terminfo entry through libunibilium in the format that
 * crates/core/src/terminfo/reader.rs's tests produce for the Rust reader.
 *   unibi_dump FILE...      parse each file with unibi_from_file
 *   unibi_dump -t NAME...   look each name up with unibi_from_term
 *   unibi_dump --ids FILE  list absolute numeric and string capability IDs */
#include <stdio.h>
#include <string.h>
#include <unibilium.h>

static void hex(const char *s) {
    if (!s) {
        fputs("-", stdout);
        return;
    }
    if (!*s) {
        fputs("\"\"", stdout);
        return;
    }
    for (; *s; s++) printf("%02x", (unsigned char)*s);
}

static void dump(const char *label, unibi_term *t) {
    printf("== %s\n", label);
    if (!t) {
        puts("fail");
        return;
    }
    fputs("b ", stdout);
    for (int v = unibi_boolean_begin_ + 1; v < unibi_boolean_end_; v++)
        putchar('0' + unibi_get_bool(t, v));
    fputs("\nn", stdout);
    for (int v = unibi_numeric_begin_ + 1; v < unibi_numeric_end_; v++)
        printf(" %d", unibi_get_num(t, v));
    putchar('\n');
    for (int v = unibi_string_begin_ + 1; v < unibi_string_end_; v++) {
        const char *s = unibi_get_str(t, v);
        if (s) {
            printf("s %d ", v - unibi_string_begin_ - 1);
            hex(s);
            putchar('\n');
        }
    }
    for (size_t i = 0; i < unibi_count_ext_bool(t); i++) {
        fputs("xb ", stdout);
        hex(unibi_get_ext_bool_name(t, i));
        printf(" %d\n", unibi_get_ext_bool(t, i));
    }
    for (size_t i = 0; i < unibi_count_ext_num(t); i++) {
        fputs("xn ", stdout);
        hex(unibi_get_ext_num_name(t, i));
        printf(" %d\n", unibi_get_ext_num(t, i));
    }
    for (size_t i = 0; i < unibi_count_ext_str(t); i++) {
        fputs("xs ", stdout);
        hex(unibi_get_ext_str_name(t, i));
        putchar(' ');
        hex(unibi_get_ext_str(t, i));
        putchar('\n');
    }
    unibi_destroy(t);
}

static int dump_ids(const char *path) {
    unibi_term *t = unibi_from_file(path);
    if (!t) {
        perror(path);
        return 1;
    }
    for (int v = unibi_numeric_begin_ + 1; v < unibi_numeric_end_; v++)
        printf("n %d %s %d\n", v, unibi_name_num(v), unibi_get_num(t, v));
    for (int v = unibi_string_begin_ + 1; v < unibi_string_end_; v++) {
        const char *value = unibi_get_str(t, v);
        printf("s %d %s %s\n", v, unibi_name_str(v), value ? value : "-");
    }
    unibi_destroy(t);
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 3 && strcmp(argv[1], "--ids") == 0)
        return dump_ids(argv[2]);
    int by_name = argc > 1 && strcmp(argv[1], "-t") == 0;
    for (int i = 1 + by_name; i < argc; i++)
        dump(argv[i], by_name ? unibi_from_term(argv[i]) : unibi_from_file(argv[i]));
    return 0;
}
