/* DashOS (R5 de docs/RUST_STD_LOOP.md): el config.h de libxkbcommon contra relibc. Solo hace falta compilar el mapa
 * que manda el compositor (xkb_keymap_new_from_string); los caminos de xkeyboard-config no existen en DashOS. */
#define _GNU_SOURCE 1
#define EXIT_INVALID_USAGE 2
#define LIBXKBCOMMON_VERSION "1.7.0"
#define LIBXKBCOMMON_TOOL_PATH "/C"
/* xkb_context_new falla si ningún cajón de mapas existe: SYS:Storage/Keymaps, que siempre está (no tiene mapas de
 * xkb; el compositor manda el suyo entero). */
#define DFLT_XKB_CONFIG_ROOT "/SYS/Storage/Keymaps"
#define DFLT_XKB_CONFIG_EXTRA_PATH "/SYS/Storage/Keymaps/xkb"
#define XLOCALEDIR "/SYS/X11/locale"
#define DEFAULT_XKB_RULES "evdev"
#define DEFAULT_XKB_MODEL "pc105"
#define DEFAULT_XKB_LAYOUT "us"
#define DEFAULT_XKB_VARIANT NULL
#define DEFAULT_XKB_OPTIONS NULL
#define HAVE_UNISTD_H 1
#define HAVE___BUILTIN_EXPECT 1
#define HAVE_MMAP 1
#define HAVE_MKOSTEMP 1
#define HAVE_POSIX_FALLOCATE 1
#define HAVE_STRNDUP 1
#define HAVE_ASPRINTF 1
#define HAVE_VASPRINTF 1
