/* This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was not
 * distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Rust con std en DashOS (docs/RUST_STD_LOOP.md): el std de Rust para musl habla con la libc con las estructuras y
 * constantes de musl; relibc usa casi siempre las mismas, pero no en todo. Aquí van, con la forma de musl, las funciones
 * en las que no casan (las saca posix/rust/abi/abi.py). Cada una llama a la de relibc, que en libc-rust.a se llama
 * __relibc_<nombre> (posix/Makefile, RENOMBRAR_RUST_*). Y dos que relibc no tiene.
 *
 * Sin cabeceras de la libc a propósito: aquí conviven las dos formas, y cada estructura se escribe a mano. */

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

void *malloc(size_t);
void free(void *);
void *memcpy(void *, const void *, size_t);
void *memset(void *, int, size_t);
size_t strlen(const char *);
int *__errno_location(void);

/* --- addrinfo: relibc pone ai_canonname antes que ai_addr; musl (y glibc), al revés. --- */

struct ai_musl {
    int ai_flags, ai_family, ai_socktype, ai_protocol;
    uint32_t ai_addrlen;
    void *ai_addr;
    char *ai_canonname;
    struct ai_musl *ai_next;
};

struct ai_relibc {
    int ai_flags, ai_family, ai_socktype, ai_protocol;
    uint32_t ai_addrlen;
    char *ai_canonname;
    void *ai_addr;
    struct ai_relibc *ai_next;
};

int __relibc_getaddrinfo(const char *, const char *, const struct ai_relibc *, struct ai_relibc **);
void __relibc_freeaddrinfo(struct ai_relibc *);

void freeaddrinfo(struct ai_musl *ai) {
    while (ai) {
        struct ai_musl *sig = ai->ai_next;
        free(ai); /* cada nodo es un solo trozo, con su dirección y su nombre detrás */
        ai = sig;
    }
}

int getaddrinfo(const char *nodo, const char *servicio, const struct ai_musl *pista, struct ai_musl **res) {
    struct ai_relibc p, *r = 0;
    if (pista) {
        memset(&p, 0, sizeof p);
        p.ai_flags = pista->ai_flags;
        p.ai_family = pista->ai_family;
        p.ai_socktype = pista->ai_socktype;
        p.ai_protocol = pista->ai_protocol;
    }
    int e = __relibc_getaddrinfo(nodo, servicio, pista ? &p : 0, &r);
    if (e != 0)
        return e;
    struct ai_musl *primero = 0, **cola = &primero;
    for (struct ai_relibc *a = r; a; a = a->ai_next) {
        size_t nombre = a->ai_canonname ? strlen(a->ai_canonname) + 1 : 0;
        struct ai_musl *m = malloc(sizeof *m + a->ai_addrlen + nombre);
        if (!m) {
            freeaddrinfo(primero);
            __relibc_freeaddrinfo(r);
            return -10; /* EAI_MEMORY */
        }
        m->ai_flags = a->ai_flags;
        m->ai_family = a->ai_family;
        m->ai_socktype = a->ai_socktype;
        m->ai_protocol = a->ai_protocol;
        m->ai_addrlen = a->ai_addrlen;
        m->ai_addr = a->ai_addr ? memcpy(m + 1, a->ai_addr, a->ai_addrlen) : 0;
        m->ai_canonname = nombre ? memcpy((char *)(m + 1) + a->ai_addrlen, a->ai_canonname, nombre) : 0;
        m->ai_next = 0;
        *cola = m;
        cola = &m->ai_next;
    }
    __relibc_freeaddrinfo(r);
    *res = primero;
    return 0;
}

/* --- sigaction: musl lleva la máscara (128 bytes) tras la función; relibc, las banderas, y su máscara es de 8. --- */

struct sa_musl {
    void *manejador;
    uint64_t mascara[16];
    int banderas;
    void *restaurador;
};

struct sa_relibc {
    void *manejador;
    int banderas;
    void *restaurador;
    uint64_t mascara;
};

int __relibc_sigaction(int, const struct sa_relibc *, struct sa_relibc *);

int sigaction(int senal, const struct sa_musl *nueva, struct sa_musl *vieja) {
    struct sa_relibc n, v;
    if (nueva) {
        n.manejador = nueva->manejador;
        n.banderas = nueva->banderas;
        n.restaurador = nueva->restaurador;
        n.mascara = nueva->mascara[0];
    }
    int r = __relibc_sigaction(senal, nueva ? &n : 0, vieja ? &v : 0);
    if (r == 0 && vieja) {
        memset(vieja, 0, sizeof *vieja);
        vieja->manejador = v.manejador;
        vieja->banderas = v.banderas;
        vieja->restaurador = v.restaurador;
        vieja->mascara[0] = v.mascara;
    }
    return r;
}

/* --- pthread_key_t: unsigned en musl (4 bytes), unsigned long en relibc (8). --- */

int __relibc_pthread_key_create(unsigned long *, void (*)(void *));
int __relibc_pthread_key_delete(unsigned long);
void *__relibc_pthread_getspecific(unsigned long);
int __relibc_pthread_setspecific(unsigned long, const void *);

int pthread_key_create(unsigned *llave, void (*destructor)(void *)) {
    unsigned long l = 0;
    int r = __relibc_pthread_key_create(&l, destructor);
    if (r == 0)
        *llave = (unsigned)l;
    return r;
}
int pthread_key_delete(unsigned llave) { return __relibc_pthread_key_delete(llave); }
void *pthread_getspecific(unsigned llave) { return __relibc_pthread_getspecific(llave); }
int pthread_setspecific(unsigned llave, const void *v) { return __relibc_pthread_setspecific(llave, v); }

/* --- La pila mínima de un hilo: 2 KB en musl, 64 KB en relibc, que da EINVAL por debajo. --- */

int __relibc_pthread_attr_setstacksize(void *, size_t);

int pthread_attr_setstacksize(void *atr, size_t tam) {
    return __relibc_pthread_attr_setstacksize(atr, tam < 65536 ? 65536 : tam);
}

/* --- Lo que relibc no tiene. --- */

int strerror_r(int, char *, size_t);

/* El strerror_r de XSI, que es el de relibc. */
int __xpg_strerror_r(int e, char *buf, size_t tam) { return strerror_r(e, buf, tam); }

long syscall(long, ...);

#if defined(__x86_64__)
#define NR_CLOCK_NANOSLEEP 230
#define NR_SCHED_GETAFFINITY 204
#define NR_ACCEPT4 288
#define NR_GETTID 186
#define NR_WAITID 247
#define NR_TIMERFD_CREATE 283
#define NR_TIMERFD_SETTIME 286
#define NR_TIMERFD_GETTIME 287
#define NR_MEMFD_CREATE 319
#else
#define NR_CLOCK_NANOSLEEP 115
#define NR_SCHED_GETAFFINITY 123
#define NR_ACCEPT4 242
#define NR_GETTID 178
#define NR_WAITID 95
#define NR_TIMERFD_CREATE 85
#define NR_TIMERFD_SETTIME 86
#define NR_TIMERFD_GETTIME 87
#define NR_MEMFD_CREATE 279
#endif

/* Las dos, por la llamada de Linux, que hace la capa. clock_nanosleep da el error, no -1. */
int clock_nanosleep(int reloj, int banderas, const void *pedido, void *resto) {
    return syscall(NR_CLOCK_NANOSLEEP, reloj, banderas, pedido, resto) == 0 ? 0 : *__errno_location();
}

int sched_getaffinity(int pid, size_t tam, void *mascara) {
    return syscall(NR_SCHED_GETAFFINITY, pid, tam, mascara) < 0 ? -1 : 0;
}

int accept4(int fd, void *dir, void *largo, int banderas) { return syscall(NR_ACCEPT4, fd, dir, largo, banderas); }
int gettid(void) { return syscall(NR_GETTID); }
int waitid(int tipo, int id, void *info, int opciones) { return syscall(NR_WAITID, tipo, id, info, opciones, 0); }
/* R5: calloop (winit) usa timerfd, y softbuffer memfd_create (por rustix); relibc no las tiene y la capa sí. */
int timerfd_create(int reloj, int banderas) { return syscall(NR_TIMERFD_CREATE, reloj, banderas); }
int timerfd_settime(int fd, int banderas, const void *nuevo, void *viejo) { return syscall(NR_TIMERFD_SETTIME, fd, banderas, nuevo, viejo); }
int timerfd_gettime(int fd, void *actual) { return syscall(NR_TIMERFD_GETTIME, fd, actual); }
int memfd_create(const char *nombre, unsigned banderas) { return syscall(NR_MEMFD_CREATE, nombre, banderas); }

/* Los atajos de std::fs::copy e io::copy: con ENOSYS, std copia leyendo y escribiendo. */
static long sin_hacer(void) {
    *__errno_location() = 38; /* ENOSYS */
    return -1;
}
long copy_file_range(int a, void *pa, int b, void *pb, size_t n, unsigned f) {
    (void)a, (void)pa, (void)b, (void)pb, (void)n, (void)f;
    return sin_hacer();
}
long sendfile(int a, int b, void *p, size_t n) {
    (void)a, (void)b, (void)p, (void)n;
    return sin_hacer();
}
long splice(int a, void *pa, int b, void *pb, size_t n, unsigned f) {
    (void)a, (void)pa, (void)b, (void)pb, (void)n, (void)f;
    return sin_hacer();
}

/* Lo que pide rustix (R7, WordCraft: guardar un fichero sin dejarlo a medias) y relibc no tiene. Los atributos
 * extendidos no existen en DashOS: ENOTSUP, que quien los copia de un fichero a otro ya espera. fstatfs: ENOSYS. */
static long sin_atributos(void) {
    *__errno_location() = 95; /* ENOTSUP */
    return -1;
}
long getxattr(const char *c, const char *n, void *v, size_t t) { (void)c, (void)n, (void)v, (void)t; return sin_atributos(); }
long lgetxattr(const char *c, const char *n, void *v, size_t t) { (void)c, (void)n, (void)v, (void)t; return sin_atributos(); }
long fgetxattr(int fd, const char *n, void *v, size_t t) { (void)fd, (void)n, (void)v, (void)t; return sin_atributos(); }
long listxattr(const char *c, char *l, size_t t) { (void)c, (void)l, (void)t; return sin_atributos(); }
long llistxattr(const char *c, char *l, size_t t) { (void)c, (void)l, (void)t; return sin_atributos(); }
long flistxattr(int fd, char *l, size_t t) { (void)fd, (void)l, (void)t; return sin_atributos(); }
int setxattr(const char *c, const char *n, const void *v, size_t t, int b) { (void)c, (void)n, (void)v, (void)t, (void)b; return (int)sin_atributos(); }
int lsetxattr(const char *c, const char *n, const void *v, size_t t, int b) { (void)c, (void)n, (void)v, (void)t, (void)b; return (int)sin_atributos(); }
int fsetxattr(int fd, const char *n, const void *v, size_t t, int b) { (void)fd, (void)n, (void)v, (void)t, (void)b; return (int)sin_atributos(); }
int removexattr(const char *c, const char *n) { (void)c, (void)n; return (int)sin_atributos(); }
int lremovexattr(const char *c, const char *n) { (void)c, (void)n; return (int)sin_atributos(); }
int fremovexattr(int fd, const char *n) { (void)fd, (void)n; return (int)sin_atributos(); }
int statfs(const char *c, void *b) { (void)c, (void)b; return (int)sin_hacer(); }
int fstatfs(int fd, void *b) { (void)fd, (void)b; return (int)sin_hacer(); }

/* La fecha de un enlace, sin seguirlo (el crate filetime). DashOS no tiene enlaces simbólicos que dar: la del camino. */
struct tiempo_us;
int utimes(const char *, const struct tiempo_us *);
int lutimes(const char *camino, const struct tiempo_us *t) { return utimes(camino, t); }

/* Procesos (R8 de docs/RUST_STD_LOOP.md): aún no. Estas dan el error, no -1. */
int pidfd_spawnp(int *pidfd, const char *f, const void *a, const void *b, char *const argv[], char *const envp[]) {
    (void)pidfd, (void)f, (void)a, (void)b, (void)argv, (void)envp;
    return 38;
}
int posix_spawn_file_actions_addchdir_np(void *a, const char *c) {
    (void)a, (void)c;
    return 38;
}
int pidfd_getpid(int fd) {
    (void)fd;
    return (int)sin_hacer();
}

/* Lo da crtbegin.o, que aquí no está. */
void *__dso_handle = &__dso_handle;

/* dl_iterate_phdr: la de relibc no ve el programa cuando es estático, y libunwind la usa para buscar las tablas de
 * desenrollar (.eh_frame_hdr, PT_GNU_EH_FRAME): sin ella, un pánico de Rust no se puede atrapar. Aquí, el programa
 * mismo, sin desplazar (no es PIE), con sus cabeceras desde la del ELF. */

struct info_phdr {
    uint64_t direccion;
    const char *nombre;
    const void *phdr;
    uint16_t n;
    unsigned long long cargas, descargas;
    size_t tls_modulo;
    void *tls_datos;
};

extern const unsigned char __ehdr_start[];

int dl_iterate_phdr(int (*llamar)(struct info_phdr *, size_t, void *), void *dato) {
    struct info_phdr i;
    memset(&i, 0, sizeof i);
    i.nombre = "";
    i.phdr = __ehdr_start + *(const uint64_t *)(__ehdr_start + 0x20); /* e_phoff */
    i.n = *(const uint16_t *)(__ehdr_start + 0x38);                   /* e_phnum */
    i.cargas = 1;
    return llamar(&i, sizeof i, dato);
}

/* Los hilos de DashOS no tienen nombre. */
int pthread_setname_np(unsigned long hilo, const char *nombre) {
    (void)hilo;
    (void)nombre;
    return 0;
}

#if defined(__x86_64__)

/* --- epoll_event: en x86-64 la de Linux (y musl) va empaquetada, 12 bytes; la de relibc no, 16. --- */

struct ee_musl {
    uint32_t sucesos;
    uint64_t dato;
} __attribute__((packed));

struct ee_relibc {
    uint32_t sucesos;
    uint64_t dato;
};

int __relibc_epoll_ctl(int, int, int, struct ee_relibc *);
int __relibc_epoll_pwait(int, struct ee_relibc *, int, int, const void *);

int epoll_ctl(int ep, int op, int fd, struct ee_musl *s) {
    struct ee_relibc r;
    if (s) {
        r.sucesos = s->sucesos;
        r.dato = s->dato;
    }
    return __relibc_epoll_ctl(ep, op, fd, s ? &r : 0);
}

int epoll_pwait(int ep, struct ee_musl *s, int max, int plazo, const void *mascara) {
    if (max <= 0 || max > (1 << 20)) {
        *__errno_location() = 22; /* EINVAL */
        return -1;
    }
    struct ee_relibc pila[32], *r = max <= 32 ? pila : malloc((size_t)max * sizeof *r);
    if (!r) {
        *__errno_location() = 12; /* ENOMEM */
        return -1;
    }
    int n = __relibc_epoll_pwait(ep, r, max, plazo, mascara);
    for (int i = 0; i < n; i++) {
        s[i].sucesos = r[i].sucesos;
        s[i].dato = r[i].dato;
    }
    if (r != pila)
        free(r);
    return n;
}

int epoll_wait(int ep, struct ee_musl *s, int max, int plazo) { return epoll_pwait(ep, s, max, plazo, 0); }

#endif

#if defined(__aarch64__)

/* --- struct stat: relibc usa en AArch64 la de x86-64 (144 bytes), y la capa también; musl, la genérica (128). --- */

struct st_relibc {
    uint64_t dev, ino, nlink;
    uint32_t mode, uid, gid, hueco;
    uint64_t rdev;
    int64_t size, blksize, blocks;
    int64_t tiempos[6];
    int64_t reservado[3];
};

struct st_musl {
    uint64_t dev, ino;
    uint32_t mode, nlink, uid, gid;
    uint64_t rdev, hueco;
    int64_t size;
    int32_t blksize, hueco2;
    int64_t blocks;
    int64_t tiempos[6];
    uint32_t nada[2];
};

int __relibc_fstatat(int, const char *, struct st_relibc *, int);
int __relibc_fstat(int, struct st_relibc *);
int __relibc_stat(const char *, struct st_relibc *);
int __relibc_lstat(const char *, struct st_relibc *);

static int a_musl(int r, const struct st_relibc *a, struct st_musl *m) {
    if (r != 0)
        return r;
    memset(m, 0, sizeof *m);
    m->dev = a->dev;
    m->ino = a->ino;
    m->mode = a->mode;
    m->nlink = (uint32_t)a->nlink;
    m->uid = a->uid;
    m->gid = a->gid;
    m->rdev = a->rdev;
    m->size = a->size;
    m->blksize = (int32_t)a->blksize;
    m->blocks = a->blocks;
    for (int i = 0; i < 6; i++)
        m->tiempos[i] = a->tiempos[i];
    return 0;
}

int fstatat(int dir, const char *camino, struct st_musl *m, int banderas) {
    struct st_relibc a;
    return a_musl(__relibc_fstatat(dir, camino, &a, banderas), &a, m);
}
int fstat(int fd, struct st_musl *m) {
    struct st_relibc a;
    return a_musl(__relibc_fstat(fd, &a), &a, m);
}
int stat(const char *camino, struct st_musl *m) {
    struct st_relibc a;
    return a_musl(__relibc_stat(camino, &a), &a, m);
}
int lstat(const char *camino, struct st_musl *m) {
    struct st_relibc a;
    return a_musl(__relibc_lstat(camino, &a), &a, m);
}

/* --- open: en AArch64, O_DIRECTORY, O_NOFOLLOW, O_DIRECT y O_LARGEFILE tienen otros valores que en x86-64; relibc y
 * la capa usan los de x86-64. Se cambian unos por otros. --- */

static int banderas_relibc(int b) {
    int r = b & ~(0x4000 | 0x8000 | 0x10000 | 0x20000);
    if (b & 0x4000) r |= 0x10000;  /* O_DIRECTORY */
    if (b & 0x8000) r |= 0x20000;  /* O_NOFOLLOW */
    if (b & 0x10000) r |= 0x4000;  /* O_DIRECT */
    if (b & 0x20000) r |= 0x8000;  /* O_LARGEFILE */
    return r;
}

int __relibc_open(const char *, int, ...);
int __relibc_openat(int, const char *, int, ...);

int open(const char *camino, int banderas, ...) {
    unsigned modo = 0;
    if (banderas & (0x40 | 0x400000)) { /* O_CREAT, O_TMPFILE */
        va_list v;
        va_start(v, banderas);
        modo = va_arg(v, unsigned);
        va_end(v);
    }
    return __relibc_open(camino, banderas_relibc(banderas), modo);
}

int openat(int dir, const char *camino, int banderas, ...) {
    unsigned modo = 0;
    if (banderas & (0x40 | 0x400000)) {
        va_list v;
        va_start(v, banderas);
        modo = va_arg(v, unsigned);
        va_end(v);
    }
    return __relibc_openat(dir, camino, banderas_relibc(banderas), modo);
}

#endif

/* R5 y R7 (docs/RUST_STD_LOOP.md): dlopen de tabla. winit abre libxkbcommon con dlopen (xkbcommon-dl); en DashOS va
 * enlazada dentro (en libwayland-client.a, que la arrastra: wayland/apoyo.c), y __dashos_xkb_tabla dice dónde está cada
 * función (la genera posix/Makefile de xkbcommon.map). Sin ella (un programa sin Wayland), el símbolo débil queda a 0
 * y todo va a relibc. */
struct dashos_simbolo {
    const char *nombre;
    void *dir;
};
extern const struct dashos_simbolo __dashos_xkb_tabla[] __attribute__((weak));
/* R7: libwayland-client, que el winit de serie (su opción wayland-dlopen) también abre con dlopen. Entonces nadie la
 * enlaza: la añade posix/enlazar.sh. */
extern const struct dashos_simbolo __dashos_wayland_tabla[] __attribute__((weak));
void *__relibc_dlopen(const char *, int);
void *__relibc_dlsym(void *, const char *);
int __relibc_dlclose(void *);
char *__relibc_dlerror(void);
int strcmp(const char *, const char *);
int strncmp(const char *, const char *, size_t);

static const char *error_dl;

static const char *base_de(const char *camino)
{
    const char *b = camino;
    for (const char *c = camino; *c; c++)
        if (*c == '/')
            b = c + 1;
    return b;
}

void *dlopen(const char *nombre, int banderas)
{
    if (nombre && __dashos_xkb_tabla && strncmp(base_de(nombre), "libxkbcommon.so", 15) == 0)
        return (void *)__dashos_xkb_tabla;
    if (nombre && __dashos_wayland_tabla && strncmp(base_de(nombre), "libwayland-client.so", 20) == 0)
        return (void *)__dashos_wayland_tabla;
    return __relibc_dlopen(nombre, banderas);
}

void *dlsym(void *asa, const char *nombre)
{
    if (asa && (asa == (void *)__dashos_xkb_tabla || asa == (void *)__dashos_wayland_tabla)) {
        for (const struct dashos_simbolo *s = asa; s->nombre; s++)
            if (strcmp(s->nombre, nombre) == 0)
                return s->dir;
        error_dl = "DashOS: el símbolo no está en la tabla de la biblioteca";
        return 0;
    }
    return __relibc_dlsym(asa, nombre);
}

int dlclose(void *asa)
{
    if (asa && (asa == (void *)__dashos_xkb_tabla || asa == (void *)__dashos_wayland_tabla))
        return 0;
    return __relibc_dlclose(asa);
}

char *dlerror(void)
{
    if (error_dl) {
        const char *e = error_dl;
        error_dl = 0;
        return (char *)e;
    }
    return __relibc_dlerror();
}
