/* La prueba de la consola de kit-c (dash_con_*, include/kit_c.h): un programa de C sin relibc, lanzado desde el Shell
   nativo como SYS:Programas/kit-consola. Dice lo que le dio el Shell, escribe en la salida y en la de errores, lee una
   línea si se lo piden (argumento "pregunta") y acaba con el código que diga el primer número de los argumentos.

   Lleva su propio arranque, como el runtime de Dash (runtime/dashos/plat.c en Dash): _start, malloc y free (un montón
   fijo que solo crece: el programa es corto), memcpy y exit con la llamada 2 del kernel. Con relibc no haría falta
   esto, pero relibc ya habla con el Shell por su cuenta (posix/linux) y leería antes el canal de arranque.

   Lo compila `make -C kernel kit-c` (con clang y ld.lld, como ./dash --dashos) y va al disco de pruebas. */
#include <stddef.h>
#include <stdint.h>
#include "kit_c.h"

/* ---- el arranque ---- */

static long svc(long n, long a, long b)
{
    register long x8 __asm__("x8") = n;
    register long x0 __asm__("x0") = a;
    register long x1 __asm__("x1") = b;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1) : "memory");
    return x0;
}

_Noreturn void exit(int codigo)
{
    svc(2, codigo, 0);
    for (;;) {
    }
}

static _Alignas(16) unsigned char monton[1 << 20];
static size_t usado;

void *malloc(size_t n)
{
    n = (n + 15) & ~(size_t)15;
    if (n > sizeof monton - usado)
        return NULL;
    void *p = monton + usado;
    usado += n;
    return p;
}

void free(void *p)
{
    (void)p;
}

void *memcpy(void *d, const void *o, size_t n)
{
    unsigned char *a = d;
    const unsigned char *b = o;
    while (n--)
        *a++ = *b++;
    return d;
}

/* ---- la prueba ---- */

/* Al registro del sistema (la llamada 1), para que la prueba lo vea por la serie. */
static void al_registro(const char *s)
{
    size_t n = 0;
    while (s[n])
        n++;
    svc(1, (long)s, (long)n);
}

static void decir(const char *s)
{
    dash_con_escribir(s, -1, 0);
}

static char *numero(int32_t x, char *b)
{
    char *p = b + 11;
    int neg = x < 0;
    unsigned u = neg ? -(unsigned)x : (unsigned)x;
    *p = 0;
    do {
        *--p = '0' + u % 10;
        u /= 10;
    } while (u);
    if (neg)
        *--p = '-';
    return p;
}

static int contiene(const char *s, const char *t)
{
    for (; *s; s++) {
        const char *a = s, *b = t;
        while (*a && *b && *a == *b)
            a++, b++;
        if (!*b)
            return 1;
    }
    return 0;
}

int main(void)
{
    char b[12], linea[128];
    int shell = dash_con_iniciar();
    const char *args = dash_con_args();
    decir("kit-consola: ");
    decir(shell ? "con Shell\n" : "sin Shell\n");
    decir("nombre: ");
    decir(dash_con_nombre());
    decir("\ncajón: ");
    decir(dash_con_cajon());
    decir("\nargumentos: [");
    decir(args);
    decir("]\ncolumnas: ");
    decir(numero(dash_con_info(0), b));
    decir(", filas: ");
    decir(numero(dash_con_info(1), b));
    decir(", teclado: ");
    decir(numero(dash_con_info(2), b));
    decir(", consola: ");
    decir(numero(dash_con_info(3), b));
    decir("\n");
    dash_con_escribir("esto va a la salida de errores\n", -1, 1);
    if (contiene(args, "pregunta")) {
        decir("¿Cómo te llamas? ");
        int32_t n = dash_con_leer(linea, sizeof linea - 1);
        if (n == DASH_CON_ROTO) {
            dash_con_salir(20);
            return 20;
        }
        linea[n > 0 ? n : 0] = 0;
        if (n > 0 && linea[n - 1] == '\n')
            linea[n - 1] = 0;
        decir("Hola, ");
        decir(linea);
        decir(".\n");
        al_registro("[kit-consola] leído: ");
        al_registro(linea);
        al_registro("\n");
    }
    int32_t codigo = 0;
    for (const char *p = args; *p; p++)
        if (*p >= '0' && *p <= '9') {
            while (*p >= '0' && *p <= '9')
                codigo = codigo * 10 + (*p++ - '0');
            break;
        }
    decir("acabo con el código ");
    decir(numero(codigo, b));
    decir("\n");
    al_registro("[kit-consola] argumentos: [");
    al_registro(args);
    al_registro("], acaba con ");
    al_registro(numero(codigo, b));
    al_registro(shell ? ", con Shell\n" : ", sin Shell\n");
    dash_con_salir(codigo);
    return codigo;
}

void _start(void)
{
    exit(main());
}
