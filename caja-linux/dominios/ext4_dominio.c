/* El /init del dominio Linux de ARM para ext2/3/4 (docs/bitacoras/pi5-instalador.md, 2026-11-27): comprueba y
 * encoge con e2fsck y resize2fs la partición que DashOS le presta (/dev/vda, entera, sin tabla) y dice el resultado.
 *
 * Sin biblioteca C (llamadas al sistema directas, como ntfs_dominio.c), para aarch64 y x86-64. En x86 no es el /init:
 * es /bin/ext4_dominio, y el /init de x86 (ntfs_dominio.c) le pasa el sitio con execve si la línea del kernel trae
 * dashos.ext4= (docs/bitacoras/x86-dominio.md, 2026-11-28). Sigue siendo el proceso 1. Lo que hace:
 *
 *  - monta devtmpfs en /dev y proc en /proc, y abre /dev/kmsg: todo lo que dice va ahí, una línea por registro, con
 *    el prefijo "dominio: " (sale por la consola del kernel: la PL011 en ARM, la temprana del 0x3F8 en x86). Si ya
 *    estaban montados (en x86, por el /init que le pasa el sitio), el montaje falla y no pasa nada;
 *  - si la línea del kernel trae dashos.hora=<segundos desde 1970>, pone el reloj a esa hora (sin ella, el reloj
 *    empieza en 1970: el dominio no tiene reloj de tiempo real). Luego, si el reloj va por detrás de la hora más
 *    reciente que apunta el superbloque (último montaje, última escritura, última comprobación), lo adelanta a esa
 *    hora más un segundo. resize2fs se niega si la última comprobación es anterior al último montaje, y e2fsck apunta
 *    como hora de la comprobación la del reloj: con el reloj atrasado, encoger un volumen montado alguna vez no
 *    funcionaría (ver la bitácora);
 *  - lee la orden de /proc/cmdline:
 *      dashos.ext4=info            e2fsck -f -n /dev/vda (no escribe nada)
 *      dashos.ext4=encoger:<bytes> paso "prueba": e2fsck -f -n; si no da 0, para.
 *                                  paso "repaso": e2fsck -f -p; vale 0 o 1 (nada que arreglar, o arreglos sin
 *                                  peligro hechos); cualquier otro código para.
 *                                  paso "encoger": resize2fs /dev/vda <K>K, con K = bytes / 1024.
 *                                  Los bytes tienen que ser múltiplo de 1024 y mayores que 0; si no, orden mala.
 *    Nunca -f en resize2fs ni -y en e2fsck: si el volumen tiene algo raro, se niegan y eso es lo que se dice. La
 *    entrada estándar es siempre /dev/null;
 *  - cada línea que escriben (salida y errores, juntos) va a /dev/kmsg como "dominio: <línea>";
 *  - al acabar: "dominio: memoria ..." (lo máximo que ocupó un hijo y la memoria del dominio) y
 *    "dominio: fin <paso> <código de salida>", con paso info, prueba, repaso o encoger (u "orden" si la orden falta
 *    o no se entiende, con código 2). Si el programa muere por una señal, el código es 128 + la señal; si no se puede
 *    ejecutar, 127;
 *  - sync y reboot(RB_POWER_OFF): en arm64 el kernel apaga con PSCI SYSTEM_OFF; en x86 sin ACPI se para (CLI y HLT).
 *
 * En arm64 no hay fork, mkdir, dup2, pipe ni open: clone(SIGCHLD), mkdirat, dup3, pipe2 y openat, que también están en
 * x86-64 (allí clone lleva flags, pila, ptid, ctid, tls; con todo a 0 menos SIGCHLD es igual que fork).
 */

#include <asm/unistd.h>

#if !defined(__aarch64__) && !defined(__x86_64__)
#error "solo aarch64 o x86-64"
#endif

typedef unsigned long u64;
typedef long i64;

/* ---- llamadas al sistema ---- */

#if defined(__aarch64__)
static i64 sc6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f)
{
    register i64 x8 __asm__("x8") = n;
    register i64 x0 __asm__("x0") = a;
    register i64 x1 __asm__("x1") = b;
    register i64 x2 __asm__("x2") = c;
    register i64 x3 __asm__("x3") = d;
    register i64 x4 __asm__("x4") = e;
    register i64 x5 __asm__("x5") = f;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory", "cc");
    return x0;
}
/* La pila llega alineada a 16 (apunta a argc). */
__asm__(".global _start\n_start:\n mov x29, #0\n mov x30, #0\n mov x0, sp\n bl principal\n1: b 1b\n");
#else
static i64 sc6(i64 n, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f)
{
    register i64 r10 __asm__("r10") = d;
    register i64 r8 __asm__("r8") = e;
    register i64 r9 __asm__("r9") = f;
    i64 r;
    __asm__ volatile("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9)
                     : "rcx", "r11", "memory");
    return r;
}
/* La pila llega alineada a 16 (apunta a argc); `call` deja la dirección de vuelta como espera la función. */
__asm__(".global _start\n_start:\n xor %ebp, %ebp\n mov %rsp, %rdi\n and $-16, %rsp\n call principal\n1: hlt\n jmp 1b\n");
#endif

#define sc(n, a, b, c) sc6((n), (i64)(a), (i64)(b), (i64)(c), 0, 0, 0)

#define AT_FDCWD (-100)
#define O_RDONLY 0
#define O_WRONLY 1
#define O_CLOEXEC 02000000
#define EINTR 4
#define SIGCHLD 17
#define CLOCK_REALTIME 0
#define REBOOT_MAGIC1 0xfee1dead
#define REBOOT_MAGIC2 672274793
#define REBOOT_POWER_OFF 0x4321fedc

static i64 abrir(const char *ruta, int flags) { return sc6(__NR_openat, AT_FDCWD, (i64)ruta, flags, 0, 0, 0); }
static i64 leer(int fd, void *b, u64 n) { return sc(__NR_read, fd, b, n); }
static i64 escribir_fd(int fd, const void *b, u64 n) { return sc(__NR_write, fd, b, n); }
static void cerrar(int fd) { sc(__NR_close, fd, 0, 0); }
static void dormir_ms(long ms)
{
    struct { i64 s, ns; } t = { ms / 1000, (ms % 1000) * 1000000L };
    sc(__NR_nanosleep, &t, 0, 0);
}

/* GCC puede llamar a estas dos por su cuenta (al iniciar un vector con una cadena más corta, por ejemplo). */
void *memset(void *d, int c, u64 n) { unsigned char *p = d; while (n--) *p++ = (unsigned char)c; return d; }
void *memcpy(void *d, const void *s, u64 n) { unsigned char *p = d; const unsigned char *q = s; while (n--) *p++ = *q++; return d; }

/* ---- texto ---- */

static u64 largo(const char *s) { u64 n = 0; while (s[n]) n++; return n; }
static int empieza(const char *s, const char *p) { while (*p) if (*s++ != *p++) return 0; return 1; }
static void unir(char *d, const char *s, u64 cap) { u64 n = largo(d), i = 0; while (s[i] && n + 1 < cap) d[n++] = s[i++]; d[n] = 0; }
static void unir_num(char *d, long v, u64 cap)
{
    char b[24]; int i = 23; b[i] = 0;
    if (v == 0) b[--i] = '0';
    int neg = v < 0; if (neg) v = -v;
    while (v) { b[--i] = '0' + v % 10; v /= 10; }
    if (neg) b[--i] = '-';
    unir(d, b + i, cap);
}
/* Un número decimal sin signo, entero hasta el final de la cadena y sin pasarse de 64 bits. -1 si no lo es. */
static int numero(const char *s, u64 *v)
{
    u64 r = 0, k = 0;
    for (; s[k]; k++) {
        if (s[k] < '0' || s[k] > '9') return -1;
        u64 d = (u64)(s[k] - '0');
        if (r > (~0UL - d) / 10) return -1;
        r = r * 10 + d;
    }
    if (k == 0) return -1;
    *v = r;
    return 0;
}

/* ---- /dev/kmsg ---- */

static int kmsg = -1;
#define PREFIJO "<5>dominio: " /* nivel 5 (notice): sale en la consola con el nivel de registro de serie */
#define MAX_LINEA 900           /* por debajo del máximo de un registro del kernel (1024 menos su cabecera) */

/* Una línea al registro, con el prefijo. Si /dev/kmsg no se pudo abrir, no hay a dónde decirlo. */
static void decir(const char *s, u64 n)
{
    static char l[sizeof PREFIJO + MAX_LINEA];
    if (kmsg < 0) return;
    if (n > MAX_LINEA) n = MAX_LINEA;
    u64 p = sizeof PREFIJO - 1;
    for (u64 i = 0; i < p; i++) l[i] = PREFIJO[i];
    for (u64 i = 0; i < n; i++) l[p + i] = s[i];
    escribir_fd(kmsg, l, p + n);
}
static void decir_txt(const char *s) { decir(s, largo(s)); }

/* ---- e2fsck y resize2fs ---- */

struct rusage_ { struct { i64 s, us; } utime, stime; i64 maxrss, resto[13]; };
static long max_rss_kb;

/* Ejecuta /bin/<prog> con `args` (que ya llevan /dev/vda donde toque), con la entrada estándar en /dev/null. Lo que
 * escribe (salida y errores) va al registro línea a línea. Devuelve el código de salida. */
static int ejecutar(const char *prog, const char *const *args)
{
    static char ruta[64], *argv[16];
    static char *envp[] = { "PATH=/bin", "LANG=C", 0 };
    ruta[0] = 0;
    unir(ruta, "/bin/", sizeof ruta);
    unir(ruta, prog, sizeof ruta);
    int n = 0;
    argv[n++] = ruta;
    for (int i = 0; args[i] && n < 15; i++) argv[n++] = (char *)args[i];
    argv[n] = 0;

    char orden[256] = "";
    unir(orden, prog, sizeof orden);
    for (int i = 1; argv[i]; i++) { unir(orden, " ", sizeof orden); unir(orden, argv[i], sizeof orden); }
    decir_txt(orden);

    int salida[2];
    if (sc(__NR_pipe2, salida, O_CLOEXEC, 0) < 0) { decir_txt("no se pudo crear la tubería"); return 127; }

    /* clone(SIGCHLD) es fork: sin pila nueva, el hijo sigue con una copia de la del padre. */
    i64 pid = sc6(__NR_clone, SIGCHLD, 0, 0, 0, 0, 0);
    if (pid < 0) { decir_txt("no se pudo crear el proceso"); cerrar(salida[0]); cerrar(salida[1]); return 127; }
    if (pid == 0) {
        i64 fd0 = abrir("/dev/null", O_RDONLY);
        if (fd0 >= 0) sc(__NR_dup3, fd0, 0, 0);
        else cerrar(0);
        sc(__NR_dup3, salida[1], 1, 0);
        sc(__NR_dup3, salida[1], 2, 0);
        sc(__NR_execve, argv[0], argv, envp);
        static const char m[] = "no se pudo ejecutar el programa\n";
        escribir_fd(1, m, sizeof m - 1);
        for (;;) sc(__NR_exit, 127, 0, 0);
    }
    cerrar(salida[1]);

    /* Línea a línea; "\r" también corta (por si acaso hay barra de progreso). */
    static char b[4096], l[MAX_LINEA];
    u64 m = 0;
    for (;;) {
        i64 r = leer(salida[0], b, sizeof b);
        if (r == -EINTR) continue;
        if (r <= 0) break;
        for (i64 i = 0; i < r; i++) {
            char c = b[i];
            if (c == '\n' || c == '\r') { if (m) decir(l, m); m = 0; }
            else { l[m++] = c; if (m == sizeof l) { decir(l, m); m = 0; } }
        }
    }
    if (m) decir(l, m);
    cerrar(salida[0]);

    int estado = 0;
    struct rusage_ ru;
    ru.maxrss = 0;
    while (sc6(__NR_wait4, pid, (i64)&estado, 0, (i64)&ru, 0, 0) == -EINTR) {}
    if (ru.maxrss > max_rss_kb) max_rss_kb = ru.maxrss;
    if ((estado & 0x7f) == 0) return (estado >> 8) & 0xff;  /* acabó: su código */
    return 128 + (estado & 0x7f);                             /* una señal */
}

/* ---- memoria ---- */

static char buf[4096];

static long meminfo(const char *clave)
{
    i64 fd = abrir("/proc/meminfo", O_RDONLY);
    if (fd < 0) return -1;
    i64 n = leer((int)fd, buf, sizeof buf - 1);
    cerrar((int)fd);
    if (n <= 0) return -1;
    buf[n] = 0;
    u64 m = largo(clave);
    for (i64 i = 0; i + (i64)m < n; i++) {
        if ((i == 0 || buf[i - 1] == '\n') && empieza(buf + i, clave)) {
            long v = 0; i += m;
            while (buf[i] == ' ') i++;
            while (buf[i] >= '0' && buf[i] <= '9') v = v * 10 + (buf[i++] - '0');
            return v;
        }
    }
    return -1;
}

/* ---- principal ---- */

static void fin(const char *paso, int codigo)
{
    char l[160] = "memoria hijo_max_kb=";
    unir_num(l, max_rss_kb, sizeof l);
    unir(l, " total_kb=", sizeof l);
    unir_num(l, meminfo("MemTotal:"), sizeof l);
    unir(l, " libre_kb=", sizeof l);
    unir_num(l, meminfo("MemFree:"), sizeof l);
    decir_txt(l);
    char f[64] = "fin ";
    unir(f, paso, sizeof f);
    unir(f, " ", sizeof f);
    unir_num(f, codigo, sizeof f);
    decir_txt(f);
    sc(__NR_sync, 0, 0, 0);
    sc6(__NR_reboot, REBOOT_MAGIC1, REBOOT_MAGIC2, REBOOT_POWER_OFF, 0, 0, 0);
    for (;;) dormir_ms(1000);  /* si el apagado vuelve: el init no puede acabar (sería un pánico) */
}

/* ---- el reloj ---- */

static u64 le32(const unsigned char *p) { return p[0] | p[1] << 8 | p[2] << 16 | (u64)p[3] << 24; }

/* La hora más reciente del superbloque de /dev/vda (s_mtime en 0x2C, s_wtime en 0x30 y s_lastcheck en 0x40, con
 * s_magic 0xEF53 en 0x38; Documentation/filesystems/ext4/super.rst). Sin los 8 bits altos (0x274 a 0x277), que solo
 * cuentan después de 2106: si hubiera basura ahí, el reloj saltaría siglos. 0 si no se puede leer o no es un ext. */
static u64 hora_superbloque(void)
{
    static unsigned char sb[1024];
    i64 fd = abrir("/dev/vda", O_RDONLY | O_CLOEXEC);
    if (fd < 0) return 0;
    i64 n = sc6(__NR_pread64, fd, (i64)sb, sizeof sb, 1024, 0, 0);
    cerrar((int)fd);
    if (n != (i64)sizeof sb || sb[0x38] != 0x53 || sb[0x39] != 0xEF) return 0;
    u64 t = le32(sb + 0x2C);
    if (le32(sb + 0x30) > t) t = le32(sb + 0x30);
    if (le32(sb + 0x40) > t) t = le32(sb + 0x40);
    return t;
}

static void poner_hora(u64 s)
{
    struct { i64 s, ns; } t = { (i64)s, 0 };
    if (sc(__NR_clock_settime, CLOCK_REALTIME, &t, 0) < 0) decir_txt("no se pudo poner la hora");
}

/* El valor de "<clave>=" en la línea del kernel (hasta el espacio), en `valor`; 0 si no está. */
static int parametro(const char *linea, i64 n, const char *clave, char *valor, u64 cap)
{
    u64 c = largo(clave);
    valor[0] = 0;
    for (i64 i = 0; i < n; i++) {
        if ((i == 0 || linea[i - 1] == ' ') && empieza(linea + i, clave)) {
            i += (i64)c;
            u64 k = 0;
            while (i < n && linea[i] != ' ' && linea[i] != '\n' && k + 1 < cap) valor[k++] = linea[i++];
            valor[k] = 0;
            return 1;
        }
    }
    return 0;
}

void principal(u64 *pila)
{
    (void)pila;
    sc(__NR_mkdirat, AT_FDCWD, "/dev", 0755);
    sc(__NR_mkdirat, AT_FDCWD, "/proc", 0555);
    sc6(__NR_mount, (i64)"devtmpfs", (i64)"/dev", (i64)"devtmpfs", 0, 0, 0);
    sc6(__NR_mount, (i64)"proc", (i64)"/proc", (i64)"proc", 0, 0, 0);
    kmsg = (int)abrir("/dev/kmsg", O_WRONLY | O_CLOEXEC);

    /* La orden y la hora, de /proc/cmdline. */
    static char linea[4096], valor[64], hora[32];
    i64 fd = abrir("/proc/cmdline", O_RDONLY), n = 0;
    if (fd >= 0) { n = leer((int)fd, linea, sizeof linea - 1); cerrar((int)fd); }
    if (n < 0) n = 0;
    linea[n] = 0;
    parametro(linea, n, "dashos.ext4=", valor, sizeof valor);
    if (parametro(linea, n, "dashos.hora=", hora, sizeof hora)) {
        u64 s;
        if (numero(hora, &s) == 0 && s < (1UL << 40)) poner_hora(s);
        else decir_txt("dashos.hora no es un número: el reloj se queda como está");
    }

    /* El disco: lo crea el kernel antes de lanzar el init, pero se espera un poco por si acaso. */
    for (int i = 0; i < 50; i++) {
        i64 d = abrir("/dev/vda", O_RDONLY | O_CLOEXEC);
        if (d >= 0) { cerrar((int)d); break; }
        if (i == 49) decir_txt("no aparece /dev/vda");
        dormir_ms(40);
    }

    /* El reloj, nunca por detrás de lo que dice el superbloque. */
    u64 sb = hora_superbloque();
    struct { i64 s, ns; } ahora = { 0, 0 };
    sc(__NR_clock_gettime, CLOCK_REALTIME, &ahora, 0);
    if (sb && (u64)ahora.s <= sb) {
        char l[96] = "reloj adelantado a la hora del superbloque más 1 s: ";
        unir_num(l, (long)(sb + 1), sizeof l);
        decir_txt(l);
        poner_hora(sb + 1);
    }

    static const char *const comprobar[] = { "-f", "-n", "/dev/vda", 0 };
    if (empieza(valor, "info") && valor[4] == 0)
        fin("info", ejecutar("e2fsck", comprobar));
    if (empieza(valor, "encoger:")) {
        u64 bytes;
        if (numero(valor + 8, &bytes) == 0 && bytes > 0 && bytes % 1024 == 0) {
            char k[32] = "";
            unir_num(k, (long)(bytes / 1024), sizeof k);
            unir(k, "K", sizeof k);
            int r = ejecutar("e2fsck", comprobar);
            if (r != 0) fin("prueba", r);
            static const char *const repasar[] = { "-f", "-p", "/dev/vda", 0 };
            r = ejecutar("e2fsck", repasar);
            if (r != 0 && r != 1) fin("repaso", r);
            const char *const encoger[] = { "/dev/vda", k, 0 };
            fin("encoger", ejecutar("resize2fs", encoger));
        }
    }
    decir_txt("orden mala: se espera dashos.ext4=info o dashos.ext4=encoger:<bytes>, con los bytes múltiplo de 1024");
    fin("orden", 2);
}
