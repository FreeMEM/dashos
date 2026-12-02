/*
    DashOS, la caja Amiga en Linux (docs/CAJA_LINUX_LOOP.md, L2): lo que la caja pide al sistema.

    Dos versiones: plataforma_dashos.c (las llamadas al kernel de DashOS, en AArch64 y en x86-64) y, para la caja como
    programa de Linux, plataforma_linux.c (L3). caja.c solo habla con el sistema por aquí.

    Los permisos de memoria son los de caja.h (P_LEER, P_ESCRIBIR).
*/
#ifndef DASHOS_PLATAFORMA_H
#define DASHOS_PLATAFORMA_H

#include <stdint.h>
#include <stddef.h>

/* Lo primero de caja_main, antes de que hable nadie (en DashOS x86-64, la frecuencia del TSC para Rust). */
void plat_iniciar(void);

/* Escribe en la consola lo que dice la caja; lo escrito (puede ser menos de `n`), o un error negativo. */
long plat_escribir(const char *s, size_t n);

/* Lo que escriben los programas por la dos.library (en Linux, la salida estándar; en DashOS, la consola). */
long plat_consola(const char *s, size_t n);

/* Los errores que la caja tiene que decir siempre (en Linux, la salida de errores; en DashOS, la consola). */
long plat_error(const char *s, size_t n);

/* El reloj monótono, en microsegundos. */
uint64_t plat_ahora_us(void);

/* Duerme el hilo que llama. */
void plat_dormir(uint64_t us);

/* Memoria nueva, a cero, proyectada en `va` con `permisos`: su llave (> 0), o un error (<= 0). */
long plat_memoria(uintptr_t va, size_t largo, int permisos);

/* Quita la memoria de plat_memoria que empieza en `va` y suelta su llave. */
void plat_memoria_quitar(uintptr_t va, long llave);

/* 1 si hay algo proyectado en la dirección `p` (para comprobar que en los 4 GB del 68k no hay nada de la caja). */
int plat_hay_memoria(uintptr_t p);

/* Un hilo que corre `f(arg)` con la pila que acaba en `pila_tope`: su número (>= 0), o un error negativo. El hilo
   acaba con plat_hilo_salir. */
long plat_hilo_crear(void (*f)(uint64_t), uintptr_t pila_tope, uint64_t arg);

/* Espera a que acabe el hilo `h`. */
void plat_hilo_unir(long h);

/* Acaba el hilo que llama. */
__attribute__((noreturn)) void plat_hilo_salir(void);

/* La hora: nanosegundos desde 1970, o 0 si el sistema no la sabe. */
uint64_t plat_hora_ns(void);

/* Acaba el proceso entero (un pánico de las bibliotecas nativas de Rust). */
__attribute__((noreturn)) void plat_acabar(int codigo);

/* El código traducido (W^X): `largo` bytes de memoria nueva, para escribir en `rw` y, la misma, para ejecutar en `rx`.
   Su llave (> 0), o un error (<= 0). */
long plat_codigo(uintptr_t rw, uintptr_t rx, size_t largo);

/* 1 si el sistema deja proyectar esa memoria para escribir y ejecutar a la vez, en `va` (DashOS no debe dejar; Linux
   no lo impide y no se comprueba: 0). */
int plat_codigo_wx(long llave, uintptr_t va);

/* Los fallos de datos del hilo que llama (en ARM, los chips: motor_emu68.c): `atiende` recibe el marco del fallo
   (fallo_a64_decodifica.h) y devuelve 1 si lo atendió (se sigue con el marco, que puede cambiar) o 0 (el proceso acaba
   con su aviso). NULL lo quita. 0 si fue bien. */
struct marco_fallo;
long plat_fallos(int (*atiende)(struct marco_fallo *m));

/* La página 0 del 68k (4 KB; ExecBase en la dirección 4): se crea proyectada para escribir en `rw` (por encima de los
   4 GB del 68k) y devuelve su llave (> 0), o un error. */
long plat_pagina0_crear(uintptr_t rw);

/* La deja ver al 68k, de solo lectura (en DashOS, en la dirección 0, con el permiso de página 0; en Linux, en
   PAGINA0_VISTA, por encima de vm.mmap_min_addr, y el JIT desvía allí lo que lee el 68k): 0 si fue bien. */
long plat_pagina0_poner(long llave);

/* 1 si el sistema no deja hacerlo otra vez ni proyectarla en otro sitio de los primeros 64 KB. */
int plat_pagina0_cerrada(long llave);

/* M4 (docs/CHIPS_LOOP.md): memoria compartida, vista en varios sitios a la vez (la memoria de la máquina entera: la
   chip RAM repetida, la ROM sobre la chip RAM con OVL). Las direcciones y los largos, alineados a 64 KB.
   - plat_reservar: deja [va, va + largo) para quien llama, sin nada (un acceso falla). 0 si fue bien; un error si ya
     había algo ahí.
   - plat_compartida: `largo` bytes nuevos, a cero, para proyectar: su llave (> 0), o un error (<= 0).
   - plat_compartida_poner: en [va, va + largo) (reservado antes), [desde, desde + largo) de la memoria de `llave`, con
     `permisos` (P_LEER o P_ESCRIBIR); con `permisos` 0, nada otra vez. Pisa lo que hubiera ahí. 0 si fue bien. */
long plat_reservar(uintptr_t va, size_t largo);
long plat_compartida(size_t largo);
long plat_compartida_poner(long llave, size_t desde, uintptr_t va, size_t largo, int permisos);

/* M4b (docs/CHIPS_LOOP.md), solo en DashOS: la llave de nacimiento que se llama `nombre` en la tabla de llaves (llamada
   56), o 0 si no hay; y el entorno de la máquina entera, que en DashOS no existe: lo pone la caja (plat_entorno lo lee,
   como en Linux). En DashOS, plat_fichero_leer lee también "llave:<nombre>" (los datos de esa llave, un objeto de
   memoria de `inicio` con la ROM: plataforma_dashos.c) y "llave:<nombre>:LEEME" (el texto que va con ella). */
long plat_llave(const char *nombre);
void plat_marca(const char *marca);   /* lo que va delante de cada trozo de plat_error */
void plat_entorno_poner(const char *nombre, const char *valor);
const char *plat_entorno(const char *nombre);

/* En Linux, lo que lee el programa de la consola (la entrada estándar): lo leído, 0 al final, o un error. */
long plat_consola_leer(char *s, size_t n);

/* En Linux, Ctrl-C en la terminal (SIGINT): llama a `f` desde el manejador de la señal. */
long plat_al_interrumpir(void (*f)(void));

/* En Linux: 1 si `ruta` existe. */
int plat_existe(const char *ruta);

/* En Linux, ficheros: lee hasta `max` bytes de `ruta` en `buf`. Lo leído, o un error negativo. */
long plat_fichero_leer(const char *ruta, void *buf, size_t max);

#endif
