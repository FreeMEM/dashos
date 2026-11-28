/*
    La caja Amiga en Linux: la red de la bsdsocket.library nativa sobre zócalos de Linux (docs/CAJA_LINUX_LOOP.md). No
    tiene oráculo (el Amiga de FS-UAE no tiene pila de red): lo esperado está escrito a mano en
    pruebas_linux/red2.esperado, de lo que dice el manual de la bsdsocket y de BSD. Hace falta el otro lado,
    pruebas_linux/servidor_red.py P (eco TCP y UDP en 127.0.0.1:P, y un cliente que entra por P+1).

    Argumento: el puerto P. Prueba gethostname, gethostbyname("localhost"), un cliente TCP, connect a un puerto cerrado,
    UDP con WaitSelect, y un servidor TCP (bind, listen, WaitSelect, accept, recv sin esperar y el cierre del otro).
*/
#include <exec/types.h>
#include <sys/types.h>
#include <sys/time.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/bsdsocket.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/ioctl.h>
#include <netdb.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct Library *SocketBase;

static void di(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

static void ip(const char *que, const UBYTE *a, LONG puerto)
{
    LONG v[6] = { (LONG)que, a[0], a[1], a[2], a[3], puerto };
    VPrintf((CONST_STRPTR)"%s %ld.%ld.%ld.%ld:%ld\n", v);
}

static void direccion(struct sockaddr_in *a, LONG puerto)
{
    UBYTE *b = (UBYTE *)a;
    for (unsigned i = 0; i < sizeof(*a); i++)
        b[i] = 0;
    a->sin_len = sizeof(*a);
    a->sin_family = AF_INET;
    a->sin_port = puerto;
    a->sin_addr.s_addr = 0x7F000001;
}

/* Espera hasta `s` segundos a poder leer de `fd`: lo que dé WaitSelect. */
static LONG esperar(LONG fd, LONG s)
{
    fd_set l;
    FD_ZERO(&l);
    FD_SET(fd, &l);
    struct timeval t;
    t.tv_sec = s;
    t.tv_usec = 0;
    return WaitSelect(fd + 1, &l, NULL, NULL, &t, NULL);
}

static char buf[256];

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    LONG p = 0;
    char *args = (char *)GetArgStr();
    if (StrToLong((CONST_STRPTR)args, &p) <= 0 || p <= 0 || p > 65000) {
        di("red2: falta el puerto\n", 0, 0, 0, 0);
        return 20;
    }
    SocketBase = OpenLibrary((CONST_STRPTR)"bsdsocket.library", 4);
    if (!SocketBase) {
        di("red2: no hay bsdsocket.library\n", 0, 0, 0, 0);
        return 20;
    }
    if (gethostname((STRPTR)buf, sizeof buf) == 0 && buf[0])
        di("gethostname: tiene nombre\n", 0, 0, 0, 0);
    struct hostent *h = gethostbyname((STRPTR) "localhost");
    if (h)
        ip("gethostbyname(localhost):", (UBYTE *)h->h_addr_list[0], 0);

    /* Cliente TCP: manda y lee el eco (en mayúsculas). */
    struct sockaddr_in a;
    direccion(&a, p);
    LONG s = socket(AF_INET, SOCK_STREAM, 0);
    if (connect(s, (struct sockaddr *)&a, sizeof a) < 0) {
        di("connect al eco: errno %ld\n", Errno(), 0, 0, 0);
    } else {
        send(s, (APTR) "eco de la caja", 14, 0);
        LONG n = 0;
        while (n < 14) {
            LONG m = recv(s, (APTR)(buf + n), 14 - n, 0);
            if (m <= 0)
                break;
            n += m;
        }
        buf[n] = 0;
        di("TCP: %ld bytes de vuelta: %s\n", n, (LONG)buf, 0, 0);
    }
    CloseSocket(s);

    /* Un puerto donde no escucha nadie. */
    direccion(&a, p + 2);
    s = socket(AF_INET, SOCK_STREAM, 0);
    LONG r = connect(s, (struct sockaddr *)&a, sizeof a);
    di("connect a un puerto cerrado: %ld, errno %ld\n", r, r < 0 ? Errno() : 0, 0, 0);
    CloseSocket(s);

    /* UDP: un datagrama al eco y su respuesta. */
    s = socket(AF_INET, SOCK_DGRAM, 0);
    direccion(&a, p);
    sendto(s, (APTR) "datagrama", 9, 0, (struct sockaddr *)&a, sizeof a);
    if (esperar(s, 5) == 1) {
        struct sockaddr_in de;
        socklen_t l = sizeof de;
        LONG n = recvfrom(s, (APTR)buf, sizeof buf - 1, 0, (struct sockaddr *)&de, &l);
        buf[n > 0 ? n : 0] = 0;
        di("UDP: %ld bytes: %s, ", n, (LONG)buf, 0, 0);
        ip("de", (UBYTE *)&de.sin_addr, de.sin_port);
    } else {
        di("UDP: no llega la respuesta\n", 0, 0, 0, 0);
    }
    CloseSocket(s);

    /* Servidor TCP en P+1: entra el cliente de servidor_red.py, dice "hola" y espera "adios". */
    s = socket(AF_INET, SOCK_STREAM, 0);
    LONG uno = 1;
    setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &uno, sizeof uno);
    direccion(&a, p + 1);
    if (bind(s, (struct sockaddr *)&a, sizeof a) < 0 || listen(s, 1) < 0) {
        di("bind o listen: errno %ld\n", Errno(), 0, 0, 0);
        CloseSocket(s);
        goto fuera;
    }
    struct sockaddr_in yo;
    socklen_t l = sizeof yo;
    getsockname(s, (struct sockaddr *)&yo, &l);
    di("escucha en P+%ld\n", yo.sin_port - p, 0, 0, 0);
    r = esperar(s, 15);
    di("WaitSelect del que escucha: %ld\n", r, 0, 0, 0);
    struct sockaddr_in otro;
    l = sizeof otro;
    LONG c = accept(s, (struct sockaddr *)&otro, &l);
    CloseSocket(s);
    if (c < 0) {
        di("accept: errno %ld\n", Errno(), 0, 0, 0);
        goto fuera;
    }
    ip("accept: entra", (UBYTE *)&otro.sin_addr, 0);
    LONG n = 0;
    while (n < 5) {
        LONG m = recv(c, (APTR)(buf + n), 5 - n, 0);
        if (m <= 0)
            break;
        n += m;
    }
    buf[n] = 0;
    di("recv: %ld bytes: %s", n, (LONG)buf, 0, 0);
    /* Sin esperar y sin nada por leer: EWOULDBLOCK. */
    LONG si = 1, no = 0;
    IoctlSocket(c, FIONBIO, (char *)&si);
    r = recv(c, (APTR)buf, sizeof buf, 0);
    di("recv sin esperar: %ld, errno %ld\n", r, r < 0 ? Errno() : 0, 0, 0);
    IoctlSocket(c, FIONBIO, (char *)&no);
    send(c, (APTR) "adios\n", 6, 0);
    /* El cliente cierra al leerlo: recv da 0. */
    r = recv(c, (APTR)buf, sizeof buf, 0);
    di("recv tras el cierre del otro: %ld\n", r, 0, 0, 0);
    CloseSocket(c);
fuera:
    CloseLibrary(SocketBase);
    return 0;
}
