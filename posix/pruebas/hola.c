/* P1a (docs/POSIX_LOOP.md): el primer programa de C con relibc en DashOS. Escribe por la salida estándar, pide memoria,
   formatea coma flotante, mira la hora, el sistema y el azar, y sale con 42. La prueba del arranque mira sus líneas.
   SPDX-License-Identifier: MPL-2.0 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <math.h>
#include <sys/mman.h>
#include <sys/utsname.h>
#include <sys/random.h>

int main(int argc, char **argv) {
    printf("posix: hola desde C con relibc (%s, %d argumento)\n", argv[0], argc);

    size_t n = 3 * 1024 * 1024;
    char *p = malloc(n);
    if (!p) {
        printf("posix: malloc MAL\n");
        return 1;
    }
    memset(p, 0x5a, n);
    unsigned long suma = 0;
    for (size_t i = 0; i < n; i += 4096)
        suma += (unsigned char)p[i];
    free(p);
    printf("posix: malloc de 3 MB %s\n", suma == 0x5a * (n / 4096) ? "bien" : "MAL");

    /* Las direcciones soltadas se vuelven a usar: 300 tramos de 1 GB, uno tras otro, no caben sin eso (hay 124 GB). Y dos
       vivos a la vez no se pisan, aunque uno caiga en el hueco de otro. */
    int tramos = 0;
    while (tramos < 300) {
        void *t = mmap(NULL, 1ul << 30, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (t == MAP_FAILED || munmap(t, 1ul << 30)) break;
        tramos++;
    }
    int *v[8];
    for (int i = 0; i < 8; i++) v[i] = mmap(NULL, 65536, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (int i = 0; i < 8; i += 2) munmap(v[i], 65536);
    for (int i = 0; i < 8; i += 2) v[i] = mmap(NULL, i == 4 ? 131072 : 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    int limpios = 1;
    for (int i = 0; i < 8; i++) limpios &= v[i] != MAP_FAILED && v[i][0] == 0;
    for (int i = 0; i < 8 && limpios; i++) v[i][0] = v[i][1023] = i + 1;
    for (int i = 0; i < 8 && limpios; i++) limpios &= v[i][0] == i + 1 && v[i][1023] == i + 1;
    printf("posix: mmap vuelve a usar las direcciones %s (%d tramos de 1 GB)\n", tramos == 300 && limpios ? "bien" : "MAL", tramos);

    printf("posix: coma flotante %.3f %s\n", sqrt(2.0), fabs(sqrt(2.0) - 1.414) < 0.001 ? "bien" : "MAL");

    struct timespec a, b;
    clock_gettime(CLOCK_MONOTONIC, &a);
    struct timespec dormir = {0, 20 * 1000 * 1000};
    nanosleep(&dormir, NULL);
    clock_gettime(CLOCK_MONOTONIC, &b);
    long ms = (b.tv_sec - a.tv_sec) * 1000 + (b.tv_nsec - a.tv_nsec) / 1000000;
    printf("posix: dormir 20 ms %s (%ld ms)\n", ms >= 20 && ms < 200 ? "bien" : "MAL", ms);

    struct utsname u;
    uname(&u);
    printf("posix: uname %s %s\n", u.sysname, u.machine);

    unsigned char r[16];
    ssize_t k = getrandom(r, sizeof r, 0);
    printf("posix: getrandom %s\n", k == 16 ? "bien" : "MAL");

    fprintf(stderr, "posix: stderr bien\n");
    return 42;
}
