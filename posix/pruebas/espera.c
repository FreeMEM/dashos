/* P4 (docs/POSIX_LOOP.md): esperar a varios descriptores con relibc en DashOS. Un eventfd (contador y semáforo), un
   timerfd que se repite cada 20 ms, poll con y sin plazo, epoll con su dato y EPOLLONESHOT, y select (que en relibc
   va sobre epoll). eventfd y timerfd, con syscall() (relibc no los trae). Un hilo escribe en el eventfd mientras el principal espera en poll. Sale con 44 si todo va bien; si
   no, con el número del paso que falló.
   SPDX-License-Identifier: MPL-2.0 */
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/epoll.h>
#include <sys/select.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>

/* relibc no trae <sys/eventfd.h> ni <sys/timerfd.h>: las llamadas, con syscall(). */
#define EFD_SEMAPHORE 1
#define EFD_NONBLOCK 04000
#define TFD_NONBLOCK 04000
static int eventfd(unsigned v, int banderas) { return (int)syscall(__NR_eventfd2, v, banderas); }
static int timerfd_create(int reloj, int banderas) { return (int)syscall(__NR_timerfd_create, reloj, banderas); }
static int timerfd_settime(int fd, int banderas, const struct itimerspec *n, struct itimerspec *v) {
    return (int)syscall(__NR_timerfd_settime, fd, banderas, n, v);
}
static int timerfd_gettime(int fd, struct itimerspec *v) { return (int)syscall(__NR_timerfd_gettime, fd, v); }

static long ms_desde(struct timespec *t0) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (t.tv_sec - t0->tv_sec) * 1000 + (t.tv_nsec - t0->tv_nsec) / 1000000;
}

static int ev;

static void *despertar(void *arg) {
    (void)arg;
    struct timespec d = {0, 30 * 1000000};
    nanosleep(&d, NULL);
    uint64_t uno = 7;
    write(ev, &uno, 8);
    return NULL;
}

#define MAL(n, ...) do { printf("espera: paso %d MAL: ", n); printf(__VA_ARGS__); printf("\n"); return n; } while (0)

int main(void) {
    struct timespec t0;
    uint64_t v;

    /* 1. eventfd: escribir suma, leer da la suma y lo deja a cero; sin nada y sin bloquear, EAGAIN. */
    ev = eventfd(0, EFD_NONBLOCK);
    if (ev < 0) MAL(1, "eventfd %d", ev);
    v = 2; write(ev, &v, 8);
    v = 3; write(ev, &v, 8);
    v = 0;
    if (read(ev, &v, 8) != 8 || v != 5) MAL(1, "leído %llu", (unsigned long long)v);
    if (read(ev, &v, 8) != -1) MAL(1, "sin nada no dio error");
    int sem = eventfd(2, EFD_SEMAPHORE | EFD_NONBLOCK);
    if (read(sem, &v, 8) != 8 || v != 1 || read(sem, &v, 8) != 8 || v != 1 || read(sem, &v, 8) != -1) MAL(1, "semáforo");
    printf("espera: eventfd suma, se vacía al leer y como semáforo da de uno en uno bien\n");

    /* 2. poll sin plazo con un hilo que escribe a los 30 ms; con plazo 0 y nada, 0 enseguida. */
    struct pollfd p[2] = {{ev, POLLIN, 0}, {1, POLLOUT, 0}};
    int n = poll(p, 1, 0);
    if (n != 0) MAL(2, "poll vacío dio %d", n);
    pthread_t h;
    clock_gettime(CLOCK_MONOTONIC, &t0);
    pthread_create(&h, NULL, despertar, NULL);
    n = poll(p, 1, -1);
    long ms = ms_desde(&t0);
    pthread_join(h, NULL);
    if (n != 1 || !(p[0].revents & POLLIN) || ms < 25 || ms > 1000) MAL(2, "poll dio %d (%x) a los %ld ms", n, p[0].revents, ms);
    read(ev, &v, 8);
    n = poll(p, 2, 50);
    if (n != 1 || p[1].revents != POLLOUT || p[0].revents != 0) MAL(2, "la salida: %d %x %x", n, p[0].revents, p[1].revents);
    clock_gettime(CLOCK_MONOTONIC, &t0);
    n = poll(p, 1, 40);
    ms = ms_desde(&t0);
    if (n != 0 || ms < 35 || ms > 1000) MAL(2, "plazo de 40 ms: %d a los %ld ms", n, ms);
    printf("espera: poll despierta cuando el hilo escribe y respeta su plazo bien\n");

    /* 3. timerfd cada 20 ms: tras 70 ms, tres vencimientos de una lectura; gettime dice el intervalo. */
    int t = timerfd_create(CLOCK_MONOTONIC, 0);
    if (t < 0) MAL(3, "timerfd_create %d", t);
    struct itimerspec its = {{0, 20 * 1000000}, {0, 20 * 1000000}};
    if (timerfd_settime(t, 0, &its, NULL) != 0) MAL(3, "settime");
    clock_gettime(CLOCK_MONOTONIC, &t0);
    if (read(t, &v, 8) != 8 || v != 1) MAL(3, "primera lectura %llu", (unsigned long long)v);
    ms = ms_desde(&t0);
    if (ms < 15 || ms > 500) MAL(3, "la primera tardó %ld ms", ms);
    struct timespec d = {0, 70 * 1000000};
    nanosleep(&d, NULL);
    if (read(t, &v, 8) != 8 || v < 3 || v > 4) MAL(3, "tras 70 ms, %llu vencimientos", (unsigned long long)v);
    struct itimerspec cur;
    timerfd_gettime(t, &cur);
    if (cur.it_interval.tv_nsec != 20 * 1000000 || cur.it_value.tv_nsec > 20 * 1000000) MAL(3, "gettime");
    printf("espera: timerfd cada 20 ms, varios vencimientos de una lectura bien\n");

    /* 4. epoll: el temporizador y el eventfd, cada uno con su dato; ONESHOT salta una vez. */
    int ep = epoll_create1(0);
    struct epoll_event e = {.events = EPOLLIN, .data.u64 = 1111};
    if (epoll_ctl(ep, EPOLL_CTL_ADD, t, &e) != 0) MAL(4, "ctl add");
    e.events = EPOLLIN | EPOLLONESHOT; e.data.u64 = 2222;
    if (epoll_ctl(ep, EPOLL_CTL_ADD, ev, &e) != 0) MAL(4, "ctl add 2");
    if (epoll_ctl(ep, EPOLL_CTL_ADD, ev, &e) != -1) MAL(4, "añadir dos veces no dio error");
    struct epoll_event fuera[4];
    n = epoll_wait(ep, fuera, 4, 1000);
    if (n != 1 || fuera[0].data.u64 != 1111) MAL(4, "el temporizador: %d", n);
    read(t, &v, 8);
    v = 1; write(ev, &v, 8);
    n = epoll_wait(ep, fuera, 4, 0);
    if (n != 1 || fuera[0].data.u64 != 2222) MAL(4, "el eventfd: %d", n);
    struct itimerspec para = {{0, 0}, {0, 0}};
    timerfd_settime(t, 0, &para, NULL);
    n = epoll_wait(ep, fuera, 4, 30);
    if (n != 0) MAL(4, "ONESHOT saltó otra vez: %d", n);
    printf("espera: epoll da el dato de cada uno y EPOLLONESHOT salta una vez bien\n");

    /* 5. select (sobre epoll en relibc): el eventfd con algo y la salida. */
    fd_set lee, escribe;
    FD_ZERO(&lee); FD_ZERO(&escribe);
    FD_SET(sem, &lee);
    FD_SET(1, &escribe);
    v = 1; write(sem, &v, 8);
    struct timeval tv = {1, 0};
    n = select(sem + 1, &lee, &escribe, NULL, &tv);
    if (n != 2 || !FD_ISSET(sem, &lee) || !FD_ISSET(1, &escribe)) MAL(5, "select dio %d", n);
    printf("espera: select ve el eventfd y la salida bien\n");

    close(ep); close(t); close(ev); close(sem);
    return 44;
}
