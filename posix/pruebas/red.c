/* P3 (docs/POSIX_LOOP.md): sockets de POSIX con relibc en DashOS. Va al disco como `C:posix-red` y lo ejecuta el guion
   del Shell (make arranque-virt), en la red de la prueba: el eco TCP del PC (10.0.2.100:7), el eco UDP del vecino
   (10.0.2.53:4007) y `tools/red_entra.py`, que entra por el 7778. La primera vez pide la red y escuchar (el guion dice
   que sí). Cada comprobación dice "bien" o "MAL"; al final, "todo bien" y el código 0, o el 10.
   SPDX-License-Identifier: MPL-2.0 */
#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <netinet/in.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

static int fallos = 0;

static void mira(const char *que, int bien) {
    printf("posix-red: %s %s\n", que, bien ? "bien" : "MAL");
    if (!bien)
        fallos++;
}

static int conectar(const char *ip, int puerto) {
    int s = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in a = {0};
    a.sin_family = AF_INET;
    a.sin_port = htons(puerto);
    inet_pton(AF_INET, ip, &a.sin_addr);
    if (s < 0 || connect(s, (struct sockaddr *)&a, sizeof a) != 0) {
        printf("posix-red: connect a %s:%d: errno %d\n", ip, puerto, errno);
        if (s >= 0)
            close(s);
        return -1;
    }
    return s;
}

/* Lee exactamente `n` bytes. */
static int leer_todo(int s, char *b, int n) {
    int hecho = 0;
    while (hecho < n) {
        ssize_t r = recv(s, b + hecho, n - hecho, 0);
        if (r <= 0)
            return hecho;
        hecho += r;
    }
    return hecho;
}

int main(void) {
    /* Nombres: localhost sale del hosts del servicio de red, por el DNS de la capa (/etc/resolv.conf). */
    struct addrinfo pista = {0}, *res = NULL;
    pista.ai_family = AF_INET;
    pista.ai_socktype = SOCK_STREAM;
    int g = getaddrinfo("localhost", "7", &pista, &res);
    char ip[32] = "";
    if (g == 0 && res)
        inet_ntop(AF_INET, &((struct sockaddr_in *)res->ai_addr)->sin_addr, ip, sizeof ip);
    mira("getaddrinfo de localhost da 127.0.0.1", g == 0 && strcmp(ip, "127.0.0.1") == 0);
    if (res)
        freeaddrinfo(res);

    /* TCP: el eco del PC. */
    int s = conectar("10.0.2.100", 7);
    const char *hola = "hola por TCP desde C\n";
    char b[256] = "";
    int n = s >= 0 && send(s, hola, strlen(hola), 0) == (ssize_t)strlen(hola) ? leer_todo(s, b, strlen(hola)) : 0;
    mira("TCP: connect, send y recv con el eco", n == (int)strlen(hola) && memcmp(b, hola, n) == 0);
    struct sockaddr_in yo = {0}, el = {0};
    socklen_t l1 = sizeof yo, l2 = sizeof el;
    mira("getsockname y getpeername", s >= 0 && getsockname(s, (struct sockaddr *)&yo, &l1) == 0 && ntohs(yo.sin_port) != 0 &&
                                          getpeername(s, (struct sockaddr *)&el, &l2) == 0 && ntohs(el.sin_port) == 7);
    /* 192 KB de ida y vuelta, en trozos de 16 KB: más que los anillos de 64 KB. */
    static char grande[16384], vuelta[16384];
    int bien = s >= 0;
    for (int vez = 0; vez < 12 && bien; vez++) {
        for (int i = 0; i < (int)sizeof grande; i++)
            grande[i] = (char)(i * 7 + vez);
        bien = write(s, grande, sizeof grande) == sizeof grande && leer_todo(s, vuelta, sizeof vuelta) == sizeof vuelta &&
               memcmp(grande, vuelta, sizeof grande) == 0;
    }
    mira("TCP: 192 KB de ida y vuelta con write y recv", bien);
    if (s >= 0)
        close(s);

    /* UDP: el eco del vecino. */
    int u = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in v = {0};
    v.sin_family = AF_INET;
    v.sin_port = htons(4007);
    inet_pton(AF_INET, "10.0.2.53", &v.sin_addr);
    struct timeval plazo = {5, 0};
    setsockopt(u, SOL_SOCKET, SO_RCVTIMEO, &plazo, sizeof plazo);
    const char *dato = "hola por UDP desde C";
    struct sockaddr_in de = {0};
    socklen_t ld = sizeof de;
    n = 0;
    if (u >= 0 && sendto(u, dato, strlen(dato), 0, (struct sockaddr *)&v, sizeof v) == (ssize_t)strlen(dato))
        n = recvfrom(u, b, sizeof b, 0, (struct sockaddr *)&de, &ld);
    mira("UDP: sendto y recvfrom con el eco", n == (int)strlen(dato) && memcmp(b, dato, n) == 0 && ntohs(de.sin_port) == 4007);
    if (u >= 0)
        close(u);

    /* Escuchar: red_entra.py entra por el 7778, manda una línea y espera el eco. */
    int o = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in aqui = {0};
    aqui.sin_family = AF_INET;
    aqui.sin_port = htons(7778);
    int sb = o >= 0 && bind(o, (struct sockaddr *)&aqui, sizeof aqui) == 0 && listen(o, 1) == 0;
    struct timeval espera = {60, 0};
    setsockopt(o, SOL_SOCKET, SO_RCVTIMEO, &espera, sizeof espera);
    struct sockaddr_in quien = {0};
    socklen_t lq = sizeof quien;
    int c = sb ? accept(o, (struct sockaddr *)&quien, &lq) : -1;
    n = 0;
    if (c >= 0) {
        int k = 0;
        while (k < (int)sizeof b - 1) {
            ssize_t r = recv(c, b + k, 1, 0);
            if (r <= 0)
                break;
            k++;
            if (b[k - 1] == '\n')
                break;
        }
        n = k;
        if (n > 0)
            send(c, b, n, 0);
        close(c);
    }
    mira("bind, listen y accept: entra uno de fuera y se le hace eco", sb && c >= 0 && n == 17 && memcmp(b, "hola desde fuera\n", 17) == 0);
    if (o >= 0)
        close(o);

    if (fallos == 0)
        printf("posix-red: todo bien\n");
    return fallos ? 10 : 0;
}
