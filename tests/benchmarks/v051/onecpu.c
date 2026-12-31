#include <unistd.h>
static long one(int name) { return name == _SC_NPROCESSORS_ONLN ? 1 : sysconf(name); }
__attribute__((used, section("__DATA,__interpose"))) static struct { const void *new, *old; } pair = { (const void *)one, (const void *)sysconf };
