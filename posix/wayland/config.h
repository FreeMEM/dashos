/* DashOS (R5 de docs/RUST_STD_LOOP.md): el config.h de libwayland-client contra relibc. */
#define PACKAGE "wayland"
#define PACKAGE_VERSION "1.23.1"
/* accept4 solo lo usa el lado del servidor. */
#define HAVE_MKOSTEMP 1
#define HAVE_POSIX_FALLOCATE 1
#define HAVE_MEMFD_CREATE 1
#define HAVE_STRNDUP 1
#define HAVE_BROKEN_MSG_CMSG_CLOEXEC 0
#define HAVE_XUCRED_CR_PID 0

/* relibc no tiene open_memstream; libwayland solo la usa para WAYLAND_DEBUG (apoyo.c da NULL: no se imprime). */
#include <stdio.h>
FILE *open_memstream(char **buffer, size_t *largo);
