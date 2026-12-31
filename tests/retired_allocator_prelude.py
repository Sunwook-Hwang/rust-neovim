"""Adapt the shared allocator prelude of the native compare drivers to retired memory.c.

The drivers (see `tests/event_multiqueue_compare.py`) used to define `xmalloc`, `xfree`,
`xrealloc` and `reovim_allocation_host` themselves to count allocations, because memory.c
was not linked into them. With memory.c retired these symbols live in libreovim_core.a and
the Rust kernels bind to the Rust table, so a second C definition would split one program
between two allocators. For the REOVIM_RUST_CORE variant the prelude therefore keeps its
counting functions but installs them through the `mem_malloc`/`mem_free` hooks of the
retired memory.c (the hooks the Rust `reovim_allocation_host` calls), and the C-only
definitions stay for the original C variant. `link` resolves the C editor symbols the Rust
tables name with dummies (`tests/api_retired_link.py`); the drivers never call them.
"""
from api_retired_link import link  # noqa: F401  (re-exported for the drivers)

_DEFINITIONS = ('void *xmalloc(size_t size) {return allocate(size);}\n'
                'void xfree(void *p) {release(p);}\n')
_HOST = 'const ReovimAllocationHost reovim_allocation_host='
_XREALLOC = 'void *xrealloc(void *p,size_t n){void *q=realloc(p,n);assert(q);return q;}'


def rust_allocator(program: str) -> str:
    """Guard the driver's own allocator definitions with `#ifndef REOVIM_RUST_CORE`."""
    assert _DEFINITIONS in program and _HOST in program, 'allocator prelude changed'
    head, rest = program.split(_HOST, 1)
    host, tail = rest.split(';', 1)
    head = head.replace(_DEFINITIONS, '')
    hooks = ('#ifdef REOVIM_RUST_CORE\n'
             '__attribute__((constructor)) static void reovim_count_allocations(void)'
             '{extern MemMalloc mem_malloc;extern MemFree mem_free;'
             'mem_malloc=allocate;mem_free=release;}\n'
             '#else\n' + _DEFINITIONS + _HOST + host + ';\n#endif\n')
    tail = tail.replace(_XREALLOC, '#ifndef REOVIM_RUST_CORE\n' + _XREALLOC + '\n#endif')
    return head + hooks + tail
