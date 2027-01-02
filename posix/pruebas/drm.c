/* G4 (docs/GPU_NATIVA_LOOP.md): la GPU desde un programa POSIX, por /dev/dri/renderD128. Con el aparato de mentira de
   QEMU (drm/prueba_motor.c) copia objetos con sus ioctl; con la V3D de la Pi 5, con su TFU. Lo demás es igual en los
   dos: abrir, versión, mmap, syncobj, dos conexiones que no se ven, dos hilos a la vez, errores y muchos objetos
   seguidos. Sale con 44 si todo va bien; si no, con el número del paso que falló.
   SPDX-License-Identifier: MPL-2.0 */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include <drm.h>
#include <v3d_drm.h>
#include <dashos_prueba_drm.h>

#define MAL(n, ...) do { printf("drm: paso %d MAL: ", n); printf(__VA_ARGS__); printf(" (errno %d)\n", errno); return n; } while (0)

static int v3d;                         /* 1 con la V3D, 0 con el aparato de mentira */

static int64_t ahora_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000000000ll + t.tv_nsec;
}

struct objeto { uint32_t asa, bus; uint64_t desplazamiento; uint32_t bytes; uint32_t *p; };

/* Un objeto con su memoria a la vista. */
static int crear(int fd, uint32_t bytes, struct objeto *o) {
    memset(o, 0, sizeof *o);
    o->bytes = bytes;
    if (v3d) {
        struct drm_v3d_create_bo c = {.size = bytes};
        if (ioctl(fd, DRM_IOCTL_V3D_CREATE_BO, &c)) return -1;
        o->asa = c.handle;
        o->bus = c.offset;
        struct drm_v3d_mmap_bo m = {.handle = c.handle};
        if (ioctl(fd, DRM_IOCTL_V3D_MMAP_BO, &m)) return -1;
        o->desplazamiento = m.offset;
    } else {
        struct drm_dashos_crear c = {.bytes = bytes};
        if (ioctl(fd, DRM_IOCTL_DASHOS_CREAR, &c)) return -1;
        o->asa = c.asa;
        o->desplazamiento = c.desplazamiento;
    }
    o->p = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, o->desplazamiento);
    return o->p == MAP_FAILED ? -1 : 0;
}

static int cerrar(int fd, struct objeto *o) {
    struct drm_gem_close c = {.handle = o->asa};
    return ioctl(fd, DRM_IOCTL_GEM_CLOSE, &c);
}

/* Copia el objeto `a` en `b` con la GPU y señala `sincro`. En la V3D, la TFU (la unidad de texturas): una imagen
   "raster" RGBA8 de 1024 puntos de ancho, con los campos de la V3D 7.1 que pone Mesa (MIT), como drm/prueba_gpu.c. */
static int copiar(int fd, struct objeto *a, struct objeto *b, uint32_t sincro, uint32_t espera_ms) {
    if (v3d) {
        const uint32_t ancho = 1024, alto = a->bytes / 4096;
        struct drm_v3d_submit_tfu t = {.icfg = 4u << 16, .iia = a->bus, .iis = ancho, .ios = alto << 16 | ancho, .ioa = b->bus,
                                       .bo_handles = {b->asa, a->asa}, .out_sync = sincro};
        t.v71.ioc = ancho << 16;
        return ioctl(fd, DRM_IOCTL_V3D_SUBMIT_TFU, &t);
    }
    struct drm_dashos_par par = {a->asa, b->asa};
    struct drm_dashos_copiar c = {.pares = (uintptr_t)&par, .cuantos = 1, .sincro = sincro, .espera_ms = espera_ms};
    return ioctl(fd, DRM_IOCTL_DASHOS_COPIAR, &c);
}

static int sincro_nuevo(int fd, uint32_t *s) {
    struct drm_syncobj_create c = {0};
    int r = ioctl(fd, DRM_IOCTL_SYNCOBJ_CREATE, &c);
    *s = c.handle;
    return r;
}

static int sincro_esperar(int fd, uint32_t s, int64_t plazo_ms) {
    struct drm_syncobj_wait w = {.handles = (uintptr_t)&s, .count_handles = 1, .timeout_nsec = ahora_ns() + plazo_ms * 1000000};
    return ioctl(fd, DRM_IOCTL_SYNCOBJ_WAIT, &w);
}

/* La señal de un syncobj como fichero (sync_file), y al revés. */
static int a_fichero(int fd, uint32_t s) {
    struct drm_syncobj_handle h = {.handle = s, .flags = DRM_SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE, .fd = -1};
    return ioctl(fd, DRM_IOCTL_SYNCOBJ_HANDLE_TO_FD, &h) ? -1 : h.fd;
}

static int de_fichero(int fd, uint32_t s, int fichero) {
    struct drm_syncobj_handle h = {.handle = s, .flags = DRM_SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE, .fd = fichero};
    int r = ioctl(fd, DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE, &h);
    return h.fd != fichero ? -2 : r;    /* el programa sigue viendo su descriptor */
}

/* Lo de linux/sync_file.h, que no está en el sysroot. */
struct sync_merge_data { char name[32]; int32_t fd2, fence; uint32_t flags, pad; };
struct sync_file_info { char name[32]; int32_t status; uint32_t flags, num_fences, pad; uint64_t sync_fence_info; };
#define SYNC_IOC_MERGE     _IOWR('>', 3, struct sync_merge_data)
#define SYNC_IOC_FILE_INFO _IOWR('>', 4, struct sync_file_info)

static int juntar(int a, int b) {
    struct sync_merge_data m = {.name = "las dos", .fd2 = b, .fence = -1};
    return ioctl(a, SYNC_IOC_MERGE, &m) ? -1 : m.fence;
}

static int estado(int f) {
    struct sync_file_info i = {.status = -9};
    return ioctl(f, SYNC_IOC_FILE_INFO, &i) ? -2 : i.status;
}

struct espera { int fd; uint32_t sincro; int r; int64_t acabo; };

static void *hilo_espera(void *x) {
    struct espera *e = x;
    e->r = sincro_esperar(e->fd, e->sincro, 3000);
    e->acabo = ahora_ns();
    return NULL;
}

/* La llamada 4 de DashOS, a pelo y sin llaves: relibc no la tiene. */
static long canal_escribir(long llave, const void *datos, long largo) {
#if defined(__aarch64__)
    register long x8 __asm__("x8") = 4, x0 __asm__("x0") = llave, x1 __asm__("x1") = (long)datos, x2 __asm__("x2") = largo,
                  x3 __asm__("x3") = 0, x4 __asm__("x4") = 0;
    __asm__ volatile("svc #0" : "+r"(x0), "+r"(x1), "+r"(x2) : "r"(x8), "r"(x3), "r"(x4) : "memory", "cc");
    return x0;
#elif defined(__x86_64__)
    register long r10 __asm__("r10") = 0, r8 __asm__("r8") = 0;
    long rax = 4, rdx = largo;
    __asm__ volatile("syscall" : "+a"(rax), "+d"(rdx), "+r"(r8) : "D"(llave), "S"(datos), "r"(r10) : "rcx", "r11", "memory", "cc");
    return rax;
#else
#error "falta la llamada al kernel de esta CPU"
#endif
}

int main(void) {
    /* 1. El nodo: en la lista de /dev/dri y con su stat de aparato 226:128. */
    int visto = 0;
    DIR *d = opendir("/dev/dri");
    for (struct dirent *e; d && (e = readdir(d));) visto |= !strcmp(e->d_name, "renderD128");
    if (d) closedir(d);
    struct stat st;
    if (stat("/dev/dri/renderD128", &st) || !S_ISCHR(st.st_mode) || st.st_rdev != (226 << 8 | 128) || !visto)
        MAL(1, "el nodo: visto %d, modo %o, aparato %llx", visto, st.st_mode, (unsigned long long)st.st_rdev);
    int fd = open("/dev/dri/renderD128", O_RDWR | O_CLOEXEC);
    if (fd < 0) MAL(1, "no abre");

    /* 2. La versión, con tres punteros a textos dentro del argumento. */
    char nombre[32] = "", fecha[32] = "", que[64] = "";
    struct drm_version v = {.name_len = 31, .name = nombre, .date_len = 31, .date = fecha, .desc_len = 63, .desc = que};
    if (ioctl(fd, DRM_IOCTL_VERSION, &v)) MAL(2, "versión");
    v3d = !strcmp(nombre, "v3d");
    if (!v3d && strcmp(nombre, "dashos-prueba")) MAL(2, "controlador \"%s\"", nombre);
    struct drm_get_cap cap = {.capability = DRM_CAP_SYNCOBJ};
    if (ioctl(fd, DRM_IOCTL_GET_CAP, &cap) || cap.value != 1) MAL(2, "sin syncobj");
    printf("drm: %s %d.%d, \"%s\": abre, da su versión y tiene syncobj bien\n", nombre, v.version_major, v.version_minor, que);

    /* 3. Dos objetos de 5 MB (más de un trozo de los del servicio), escritos por aquí y copiados por la GPU. */
    struct objeto a, b;
    const uint32_t bytes = 5 << 20, n = bytes / 4;
    if (crear(fd, bytes, &a) || crear(fd, bytes, &b)) MAL(3, "crear");
    for (uint32_t i = 0; i < n; i++) a.p[i] = i * 2654435761u;
    uint32_t s;
    if (sincro_nuevo(fd, &s) || copiar(fd, &a, &b, s, 20) || sincro_esperar(fd, s, 3000)) MAL(3, "copiar");
    uint32_t malos = 0;
    for (uint32_t i = 0; i < n; i++) malos += b.p[i] != i * 2654435761u;
    if (malos) MAL(3, "%u de %u palabras mal", malos, n);
    printf("drm: la GPU copia 5 MB entre dos objetos y avisa por su syncobj bien\n");

    /* 4. La memoria sigue viva con el objeto cerrado, mientras esté proyectada. */
    if (cerrar(fd, &a)) MAL(4, "cerrar");
    a.p[n - 1] = 77;
    if (a.p[0] != 0 || a.p[1] != 2654435761u || a.p[n - 1] != 77) MAL(4, "la memoria cambió al cerrar el objeto");
    if (munmap(a.p, bytes)) MAL(4, "munmap");

    /* 5. Otra conexión no ve los objetos de esta. */
    int otro = open("/dev/dri/renderD128", O_RDWR);
    if (otro < 0) MAL(5, "la segunda conexión no abre");
    if (mmap(NULL, bytes, PROT_READ, MAP_SHARED, otro, b.desplazamiento) != MAP_FAILED) MAL(5, "proyecta el objeto de otra");
    if (cerrar(otro, &b) == 0) MAL(5, "cierra el objeto de otra");
    struct objeto c;
    if (crear(otro, 4096, &c)) MAL(5, "crear en la otra");
    c.p[0] = 5;
    close(otro);
    if (c.p[0] != 5 || b.p[1] != 2654435761u) MAL(5, "al cerrar la otra se perdió memoria");
    munmap(c.p, 4096);
    printf("drm: dos conexiones no se ven los objetos y cerrar una no toca la otra bien\n");

    /* 6. Un hilo espera a la GPU mientras este sigue llamando (dos vías). Con el aparato de mentira, 300 ms. */
    uint32_t s2;
    struct objeto g;
    if (crear(fd, bytes, &g) || sincro_nuevo(fd, &s2)) MAL(6, "crear");
    struct espera e = {.fd = fd, .sincro = s2, .r = -1};
    if (copiar(fd, &b, &g, s2, 300)) MAL(6, "copiar");
    pthread_t h;
    int64_t t0 = ahora_ns();
    pthread_create(&h, NULL, hilo_espera, &e);
    int llamadas = 0;
    while (ahora_ns() - t0 < 100 * 1000000ll) {
        if (ioctl(fd, DRM_IOCTL_GET_CAP, &cap)) MAL(6, "una llamada con otro hilo dentro");
        llamadas++;
    }
    pthread_join(h, NULL);
    if (e.r || llamadas < 10) MAL(6, "la espera del hilo dio %d; %d llamadas a la vez", e.r, llamadas);
    if (!v3d && e.acabo - t0 < 200 * 1000000ll) MAL(6, "la espera acabó antes que la GPU");
    if (g.p[1] != 2654435761u) MAL(6, "la copia");
    printf("drm: un hilo espera a la GPU y otro sigue llamando a la vez bien\n");

    /* 11. Las señales como ficheros, como las junta Mesa: una ya acabada y otra que tarda (300 ms en el aparato de
       mentira) se juntan en una, que llega cuando acaban las dos. */
    uint32_t s4, s5;
    if (sincro_nuevo(fd, &s4) || sincro_nuevo(fd, &s5)) MAL(11, "syncobj");
    t0 = ahora_ns();
    if (copiar(fd, &b, &g, s4, 300)) MAL(11, "copiar");
    int f1 = a_fichero(fd, s), f2 = a_fichero(fd, s4), f3 = juntar(f1, f2);
    if (f1 < 0 || f2 < 0 || f3 < 0) MAL(11, "las señales como ficheros: %d, %d y juntas %d", f1, f2, f3);
    if (estado(f1) != 1) MAL(11, "la señal acabada no lo dice");
    if (!v3d && estado(f3) != 0) MAL(11, "las dos juntas acaban antes de tiempo");
    if (close(f1) || close(f2) || de_fichero(fd, s5, f3)) MAL(11, "de fichero a syncobj");
    if (sincro_esperar(fd, s5, 3000)) MAL(11, "esperar a las dos");
    if (!v3d && ahora_ns() - t0 < 250 * 1000000ll) MAL(11, "no esperó a la que tarda");
    if (estado(f3) != 1) MAL(11, "las dos juntas no dicen que acabaron");
    int tercero = open("/dev/dri/renderD128", O_RDWR);
    uint32_t s6;
    if (tercero < 0 || sincro_nuevo(tercero, &s6)) MAL(11, "otra conexión");
    if (de_fichero(tercero, s6, f3) != -1 || errno != EINVAL) MAL(11, "una señal de otra conexión");
    if (de_fichero(fd, s5, 0) != -1 || errno != EINVAL || de_fichero(fd, s5, 999) != -1 || errno != EBADF) MAL(11, "un descriptor que no es una señal");
    close(tercero);
    for (int i = 0; i < 1000; i++) {    /* muchas más de las que caben a la vez: cerrar las devuelve */
        int f = a_fichero(fd, s), dos = dup(f);
        if (f < 0 || close(f) || estado(dos) != 1 || close(dos)) MAL(11, "la señal %d", i);
    }
    if (estado(f3) != 1 || close(f3) || estado(f3) != -2 || errno != EBADF) MAL(11, "cerrar la señal");
    printf("drm: las señales van y vuelven como ficheros, y juntas esperan a las dos bien\n");

    /* 7. Los errores, con los números de Linux: plazo vencido, asa mala, puntero nulo, ioctl desconocido, y lo que
       todavía no hay (dar un descriptor de un objeto). */
    uint32_t s3;
    if (sincro_nuevo(fd, &s3)) MAL(7, "syncobj");
    struct drm_syncobj_wait w = {.handles = (uintptr_t)&s3, .count_handles = 1, .timeout_nsec = ahora_ns() + 20000000, .flags = DRM_SYNCOBJ_WAIT_FLAGS_WAIT_FOR_SUBMIT};
    if (ioctl(fd, DRM_IOCTL_SYNCOBJ_WAIT, &w) != -1 || errno != ETIME) MAL(7, "plazo vencido");
    struct objeto falso = {.asa = 9999};
    if (cerrar(fd, &falso) != -1 || errno != EINVAL) MAL(7, "asa mala");
    w.handles = 0;
    if (ioctl(fd, DRM_IOCTL_SYNCOBJ_WAIT, &w) != -1 || errno != EFAULT) MAL(7, "puntero nulo");
    if (ioctl(fd, DRM_IOWR(DRM_COMMAND_BASE + 0x5f, struct drm_get_cap), &cap) != -1 || errno != EINVAL) MAL(7, "ioctl desconocido");
    if (ioctl(fd, 0x5401, &cap) != -1 || errno != ENOTTY) MAL(7, "ioctl de otra clase");
    struct drm_prime_handle ph = {.handle = b.asa};
    if (ioctl(fd, DRM_IOCTL_PRIME_HANDLE_TO_FD, &ph) != -1 || errno != EOPNOTSUPP) MAL(7, "PRIME");
    struct drm_set_version sv = {0};
    if (ioctl(fd, DRM_IOCTL_SET_VERSION, &sv) != -1 || errno != EACCES) MAL(7, "lo que es de root");
    printf("drm: los errores son los de Linux bien\n");

    /* 8. Muchos objetos seguidos: 1,5 GB en total, así que la memoria tiene que volver al sistema. */
    t0 = ahora_ns();
    for (int i = 0; i < 400; i++) {
        struct objeto o;
        if (crear(fd, 4 << 20, &o)) MAL(8, "crear el %d", i);
        if (o.p[0] || o.p[(4 << 18) - 1]) MAL(8, "el %d no viene a cero", i);
        o.p[0] = o.p[(4 << 18) - 1] = i + 1;
        if (cerrar(fd, &o) || munmap(o.p, 4 << 20)) MAL(8, "cerrar el %d", i);
    }
    long ms = (ahora_ns() - t0) / 1000000;
    printf("drm: 400 objetos de 4 MB, uno tras otro, en %ld ms bien\n", ms);

    /* 9. Más conexiones de las que hay (40 vías entre todas): las que no caben dan error y, al cerrarlas, vuelven. */
    int muchas[60], abiertas = 0;
    for (int i = 0; i < 60; i++) {
        muchas[i] = open("/dev/dri/renderD128", O_RDWR);
        if (muchas[i] >= 0) abiertas++;
        else if (errno != EMFILE) MAL(9, "abrir la %d", i);
    }
    if (abiertas < 30 || abiertas > 40 || ioctl(fd, DRM_IOCTL_GET_CAP, &cap)) MAL(9, "%d abiertas", abiertas);
    for (int i = 0; i < 60; i++) if (muchas[i] >= 0) close(muchas[i]);
    int otra_vez = -1;
    for (int i = 0; i < 200 && otra_vez < 0; i++) {
        struct timespec poco = {0, 5000000};
        nanosleep(&poco, NULL);
        otra_vez = open("/dev/dri/renderD128", O_RDWR);
    }
    if (otra_vez < 0) MAL(9, "no vuelve a abrir");
    close(otra_vez);
    printf("drm: %d conexiones a la vez, las que sobran dan EMFILE y al cerrarlas vuelven bien\n", abiertas);

    /* 12. Un programa que no habla el protocolo: un mensaje más largo de la cuenta por el canal del servicio (la llave 1
       de esta prueba es "drm"). El servicio lo tira y sigue con los demás. */
    long mandado = canal_escribir(1, muchas, 200);
    if (mandado != 0) MAL(12, "mandar el mensaje largo: %ld", mandado);
    otra_vez = open("/dev/dri/renderD128", O_RDWR);
    if (otra_vez < 0) MAL(12, "tras un mensaje largo, el servicio no contesta");
    close(otra_vez);
    printf("drm: un mensaje que no es del protocolo no para el servicio bien\n");

    /* 10. Lo que cuesta una llamada, para tenerlo medido, y el descriptor cerrado. */
    t0 = ahora_ns();
    for (int i = 0; i < 1000; i++) ioctl(fd, DRM_IOCTL_GET_CAP, &cap);
    printf("drm: 1000 ioctl en %ld us\n", (long)((ahora_ns() - t0) / 1000));
    close(fd);
    if (ioctl(fd, DRM_IOCTL_GET_CAP, &cap) != -1 || errno != EBADF) MAL(10, "el descriptor cerrado");
    printf("drm: prueba entera bien\n");
    return 44;
}
