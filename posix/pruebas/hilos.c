/* P2 (docs/POSIX_LOOP.md): hilos de POSIX con relibc en DashOS. Cuatro hilos suman con un mutex, una variable de
   condición los suelta a la vez, cada uno ve su propio TLS y su propio gettid, se unen con su resultado, y 300 hilos
   seguidos (más de los 256 que el kernel deja sin unir) se crean y se unen. Sale con 43 si todo va bien.
   SPDX-License-Identifier: MPL-2.0 */
#include <pthread.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>
#include <sys/syscall.h>

#define HILOS 4
#define VUELTAS 20000

static pthread_mutex_t cerrojo = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t salida = PTHREAD_COND_INITIALIZER;
static int listos = 0, adelante = 0;
static long suma = 0;
static __thread int propio = 0;
static long tids[HILOS];

static void *trabajar(void *arg) {
    long n = (long)arg;
    propio = (int)n + 100;
    tids[n] = syscall(__NR_gettid);
    pthread_mutex_lock(&cerrojo);
    listos++;
    while (!adelante)
        pthread_cond_wait(&salida, &cerrojo);
    pthread_mutex_unlock(&cerrojo);
    for (int i = 0; i < VUELTAS; i++) {
        pthread_mutex_lock(&cerrojo);
        suma++;
        pthread_mutex_unlock(&cerrojo);
    }
    struct timespec d = {0, 1000 * 1000};
    nanosleep(&d, NULL);
    return (void *)(long)(propio == (int)n + 100 ? n + 1 : -1);
}

static void *nada(void *arg) {
    return arg;
}

int main(void) {
    int fallos = 0;
    pthread_t h[HILOS];
    for (long i = 0; i < HILOS; i++)
        if (pthread_create(&h[i], NULL, trabajar, (void *)i) != 0)
            fallos++;
    /* Que esperen todos en la condición, y adelante a la vez. */
    for (;;) {
        pthread_mutex_lock(&cerrojo);
        int l = listos;
        pthread_mutex_unlock(&cerrojo);
        if (l == HILOS)
            break;
        sched_yield();
    }
    pthread_mutex_lock(&cerrojo);
    adelante = 1;
    pthread_cond_broadcast(&salida);
    pthread_mutex_unlock(&cerrojo);
    long resultados = 0;
    for (int i = 0; i < HILOS; i++) {
        void *r = NULL;
        pthread_join(h[i], &r);
        resultados += (long)r;
    }
    int tid_bien = syscall(__NR_gettid) != tids[0];
    for (int i = 0; i < HILOS; i++)
        for (int j = i + 1; j < HILOS; j++)
            tid_bien = tid_bien && tids[i] != tids[j];
    printf("posix-hilos: %d hilos suman %ld con un mutex %s\n", HILOS, suma, suma == (long)HILOS * VUELTAS ? "bien" : "MAL");
    printf("posix-hilos: condición, join y TLS de cada uno %s\n", resultados == HILOS * (HILOS + 1) / 2 ? "bien" : "MAL");
    printf("posix-hilos: gettid distinto en cada hilo %s\n", tid_bien ? "bien" : "MAL");
    fallos += suma != (long)HILOS * VUELTAS || resultados != HILOS * (HILOS + 1) / 2 || !tid_bien;
    int unidos = 0;
    for (long i = 0; i < 300; i++) {
        pthread_t x;
        void *r = NULL;
        if (pthread_create(&x, NULL, nada, (void *)i) == 0 && pthread_join(x, &r) == 0 && (long)r == i)
            unidos++;
    }
    printf("posix-hilos: 300 hilos creados y unidos uno tras otro: %d %s\n", unidos, unidos == 300 ? "bien" : "MAL");
    fallos += unidos != 300;
    return fallos ? 1 : 43;
}
