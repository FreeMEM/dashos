/*
    DashOS, M4 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux de ARM (maquina.h), con Emu68. Lo
    mismo que maquina.c (x86, RelevoJIT), con lo común en maquina_comun.c; aquí, cómo ve el 68k la memoria y los chips
    con Emu68, que usa las direcciones del 68k como direcciones del proceso (base 0).

    La memoria: los 16 MB del Amiga (`mem`) son una memoria compartida (plat_compartida), entera en MEM_VA para la caja
    y los chips, y página a página (64 KB) en su propia dirección para el 68k:
    - la chip RAM y la slow RAM, para leer y escribir; la chip RAM repetida ($080000-$1FFFFF), la misma memoria otra
      vez (la misma página de la compartida en varios sitios);
    - la ROM y su espejo, de solo lectura: lo escrito falla y se pierde;
    - OVL: en $010000-$07FFFF, la ROM de solo lectura en vez de la chip RAM (se cambia la proyección cuando cambia
      OVL); lo escrito falla y se pierde;
    - lo demás (los CIA, los chips, el reloj, la autoconfiguración, nada), sin proyectar: falla.
    Los primeros 64 KB ($000000-$00FFFF) no se pueden proyectar en su dirección (Linux, vm.mmap_min_addr): fallan, y se
    leen y escriben en MEM_VA (o en la ROM, con OVL). Lo que Emu68 lee él mismo de ahí (las líneas de su caché de
    instrucciones al traducir, los vectores al tomar una excepción) va también a MEM_VA (dashos_dir, "DashOS
    0020-maquina-entera" en el submódulo de Emu68). Las lecturas con dirección absoluta de la página 0 ya no se desvían
    a PAGINA0_VISTA (lo de la caja nativa, 0018).

    Lo que falla: el manejador de fallos (plat_fallos) decodifica la carga o el guardado de A64 (fallo_a64_decodifica.h),
    lo hace con leer y escribir (maquina_comun.c: la memoria, los chips, lo que no hay) y sigue tras la instrucción; y
    reescribe el sitio con un trampolín (K7, trampolin_a64.h), así que los accesos siguientes de ese sitio no pasan por
    el kernel. Por el trampolín no van (vuelven a fallar, y el manejador corre con la FPU y SIMD guardadas por el
    kernel): las escrituras en PRA y DDRA del CIA-A (pueden cambiar OVL, y con él las proyecciones) y, con la traza, lo
    que escribe en ella (los chips y lo que no hay). Por encima de los 16 MB no hay nada (lee 0): Emu68 es un 68040,
    con 32 bits de dirección, como un A500 con una placa aceleradora sin memoria arriba.

    La CPU: el 68040 de Emu68 (no tiene modo 68000), con su FPU. Al encender, CACR a 0 (las cachés apagadas: así queda
    un 68040 tras el reinicio, por su manual), y con la caché de instrucciones apagada Emu68 traduce leyendo la memoria
    y comprueba cada bloque antes de ejecutarlo (0020): AROS cambia su tabla de saltos con SetFunction antes de
    encender las cachés, y con ellas encendidas desde el principio (como el Emu68 de la PiStorm) se quedaba con lo
    traducido de antes. El Kickstart 3.1 las enciende enseguida; el 1.3 no las toca.

    El tiempo: la hora es el contador de instrucciones de Emu68 por 8 ciclos (motor_ciclos, como en K6-K8) más lo
    saltado en STOP. El plazo de los chips (K8, dashos_plazo) hace volver a MainLoop, que llama a gancho(): pone los
    chips al día, mira OVL, las capturas y la traza, atiende STOP (la hora salta de plazo en plazo hasta que el nivel de
    los chips pasa la máscara del SR) y RESET (reinicia los chips y los CIA; la CPU sigue), y acaba la corrida poniendo
    el PC a 0. El nivel de los chips va a INTF.IPL tras cada acceso y en cada plazo: MainLoop toma la interrupción con
    su autovector (0020), como cualquier nivel del 1 al 6.

    Fichero propio de DashOS (MPL-2.0). Se compila con -mgeneral-regs-only: lo que corre desde un trampolín (maquina_
    trampolin y lo que llama) no puede tocar los registros de la FPU y SIMD, que el código traducido tiene vivos.
*/

#include "maquina_comun.c"
#include "fallo_a64_decodifica.h"
#include "fallo_a64.h"
#include "trampolin_a64.h"

extern uint64_t dashos_plazo;                       /* motor_emu68.c: el plazo, en instrucciones */
extern uintptr_t dashos_baja_base;                  /* Emu68 (0020) */
extern uint32_t dashos_baja_fin;
extern uint32_t dashos_excepciones[256];
void motor_olvidar(void);

#define MEM_VA     0x0000000600000000UL   /* los 16 MB, para la caja y los chips (por encima de 4 GB) */
#define CICLOS_POR_INSTRUCCION 8          /* como motor_ciclos (motor_emu68.c) */

static long llave_mem;
static uint64_t limite = UINT64_MAX;
static int en_senal, en_gancho, fin, codigo_fin, olvidar, corriendo;
static uint32_t pc_visto;

/* Antes de arrancar, el contador de Emu68 no vale (MainLoop lo pone a 0 al entrar). */
static uint64_t hora(void) { return (corriendo ? motor_ciclos() : 0) + salto; }
static uint32_t pc_ahora(void) { return pc_visto; }

/* --- Las proyecciones --- */

/* La página `p` (64 KB) en su dirección del 68k. La 0 no se puede (se atiende por el fallo). */
static void motor_pagina(uint32_t p, enum tipo t)
{
    if (p == 0) return;
    uint32_t dir = p * PAGINA;
    long r;
    switch (t) {
    case T_RAM: r = plat_compartida_poner(llave_mem, dir, dir, PAGINA, P_ESCRIBIR); break;
    case T_CHIP_ESPEJO: r = plat_compartida_poner(llave_mem, dir & (chip_largo - 1), dir, PAGINA, P_ESCRIBIR); break;
    case T_ROM: r = plat_compartida_poner(llave_mem, dir, dir, PAGINA, P_LEER); break;
    case T_OVL: r = plat_compartida_poner(llave_mem, ROM + (dir & (ROM_LEN - 1)), dir, PAGINA, P_LEER); break;
    default: r = plat_compartida_poner(0, 0, dir, PAGINA, 0); break;
    }
    if (r) dice("maquina: la página $%06x no se puede proyectar (%ld)\n", dir, r);
}

/* OVL cambió: lo que Emu68 lee de la memoria baja viene de la ROM o de la chip RAM, y lo traducido de ahí ya no vale
   (se olvida en el gancho: desde un fallo, la unidad que corre seguiría viva). */
static void motor_ovl(int ovl)
{
    dashos_baja_base = MEM_VA + (ovl ? ROM : 0);
    olvidar = 1;
    if (!en_gancho) dashos_plazo = 0;
}

/* N1: lo que escribe el DMA del disco en la chip RAM. Nada que hacer: con las cachés apagadas Emu68 comprueba cada
   bloque antes de ejecutarlo (0020), y con ellas encendidas es el programa el que las vacía tras el DMA, como en un
   68040 de verdad (CachePostDMA, CacheClearU). */
static void motor_dma(uint32_t desde, uint32_t largo)
{
    (void)desde;
    (void)largo;
}

/* --- El nivel y el plazo (también desde un trampolín) --- */

static void motor_nivel(unsigned n) { motor_maquina_nivel(n); }

/* El plazo de los chips (o el final de la corrida), en instrucciones del contador de Emu68, por arriba. */
static void motor_plazo(void)
{
    uint64_t p = plazo < limite ? plazo : limite;
    if (fin || olvidar) p = 0;
    if (p == UINT64_MAX) {
        dashos_plazo = ~0ULL;
        return;
    }
    uint64_t c = p > salto ? p - salto : 0;
    dashos_plazo = c / CICLOS_POR_INSTRUCCION + (c % CICLOS_POR_INSTRUCCION != 0);
}

/* Tras leer o escribir en los chips: el plazo y el nivel; OVL, las capturas y la traza, enseguida si se puede (en el
   manejador de fallos o en el gancho) y si no en el gancho siguiente (desde un trampolín no se escribe nada). */
static void tras_chips(uint64_t h, int escritura, uint32_t valor, unsigned largo)
{
    rearmar(h);
    if (en_senal || en_gancho) mirar(escritura, valor, largo);
}

/* La traza de las excepciones: Emu68 las cuenta por su vector (dashos_excepciones, 0020). De las interrupciones sale
   la primera de cada nivel; de las demás, cada vez que se ven (con cuántas, si son varias). */
static uint32_t excepciones_vistas[64];

/* (En x86 la traza las ve por la página 0, que es del anfitrión; aquí no hay páginas así.) */
static void vector_leido(uint32_t dir) { (void)dir; }

static void mirar_excepciones(void)
{
    for (unsigned n = 2; n < 64; n++) {
        uint32_t d = dashos_excepciones[n] - excepciones_vistas[n];
        if (!d) continue;
        excepciones_vistas[n] += d;
        if (n >= 25 && n <= 30) {
            if (interrupciones[n - 24] == 0) tz("interrupción de nivel %u (la primera)", n - 24);
            interrupciones[n - 24] += d;
            continue;
        }
        excepciones += d;
        const char *nombre = n < sizeof nombre_vector / sizeof *nombre_vector ? nombre_vector[n] : 0;
        if (d > 1) {
            if (nombre) tz("excepción %u (%s), %u veces", n, nombre, d);
            else tz("excepción %u, %u veces", n, d);
        } else if (nombre) tz("excepción %u (%s)", n, nombre);
        else if (n >= 32 && n < 48) tz("excepción %u (TRAP #%u)", n, n - 32);
        else tz("excepción %u", n);
    }
}

/* --- Los accesos que fallan --- */

/* ¿Hace el 68k este acceso a `d` directamente, sobre lo proyectado? */
static int directo(uint64_t d, int escribe)
{
    if (d < PAGINA || d >= MEM_LEN) return 0;
    enum tipo t = (enum tipo)tipo[d / PAGINA];
    return t == T_RAM || t == T_CHIP_ESPEJO || (!escribe && (t == T_ROM || t == T_OVL));
}

/* ¿Puede ir por un trampolín (sin escribir en la traza ni cambiar las proyecciones)? */
static int por_trampolin_un(uint32_t d, int escribe)
{
    enum tipo t = d < MEM_LEN ? (enum tipo)tipo[d / PAGINA] : T_NADA;
    switch (t) {
    case T_RAM:
    case T_CHIP_ESPEJO:
    case T_ROM: return 1;
    case T_OVL: return !escribe || !traza;
    case T_CIA:
        /* PRA y DDRA del CIA-A (A12 a 0, registros 0 y 2): OVL */
        if (escribe && !(d & 0x1000) && (((d >> 8) & 0xF) == 0 || ((d >> 8) & 0xF) == 2)) return 0;
        return !traza;
    default: return !traza;
    }
}

static int por_trampolin(uint32_t d, unsigned largo, int escribe)
{
    return por_trampolin_un(d, escribe) && por_trampolin_un(d + largo - 1, escribe);
}

/* `n` bytes (1 a 8) en `d`, de o hacia el trozo `t` (en el orden del 68k), de 4 en 4 como mucho. Un trozo que cruza de
   una página de 64 KB a otra (o no está alineado a su largo) va byte a byte. Por encima de los 16 MB no hay nada: el
   68040 de Emu68 tiene 32 bits de dirección, y una placa aceleradora sin memoria ahí lee 0 (no se repiten los 16 MB
   del 68000: AROS busca memoria arriba y la encontraría encima de la chip RAM). */
static void bus_trozo(uint32_t d, trozo *t, unsigned n, int escribe)
{
    for (unsigned hecho = 0; hecho < n;) {
        unsigned k = n - hecho < 4 ? n - hecho : 4;
        uint32_t a = d + hecho;
        if (k == 3 || (a & (k - 1)) || (a / PAGINA) != ((a + k - 1) / PAGINA)) k = 1;
        if (a >= MEM_LEN) {
            a_nadie(a, escribe, T_NADA, 0, k);
            if (!escribe)
                for (unsigned j = 0; j < k; j++) t->b[hecho + j] = 0;
        } else if (escribe) {
            uint32_t v = 0;
            for (unsigned j = 0; j < k; j++) v = v << 8 | t->b[hecho + j];
            escribir(0, a, v, k);
        } else {
            uint32_t v = leer(0, a, k);
            for (unsigned j = 0; j < k; j++) t->b[hecho + j] = (uint8_t)(v >> (8 * (k - 1 - j)));
        }
        hecho += k;
    }
}

/* El acceso `a` de `ins` sobre el marco `m`, si es de la máquina (algo no proyectado de los 4 GB del 68k): pone los
   registros y el PC + 4 en el marco y devuelve 1. 0 si no es suyo (o, desde un trampolín, si no puede ir por él). */
static int maquina_atiende(marco_fallo *m, struct acceso *a, int trampolin)
{
    unsigned largo = a->tam * a->pares;
    if (a->dir >= 0x100000000ULL || a->dir + largo > 0x100000000ULL) return 0;
    uint32_t dir = (uint32_t)a->dir;
    if (directo(dir, a->escribe) && directo(dir + largo - 1, a->escribe)) return 0;
    if (trampolin && !por_trampolin(dir, largo, a->escribe)) return 0;
    unsigned regs[2] = { a->rt, a->rt2 };
    uint64_t valores[2] = { 0, 0 };
    for (int k = 0; k < a->pares; k++) {
        trozo t = { .d = 0 };
        uint32_t d = dir + (uint32_t)k * a->tam;
        if (a->escribe) {
            trozo_guardar(&t, a->tam, reg_x(m, regs[k]));
            bus_trozo(d, &t, a->tam, 1);
        } else {
            bus_trozo(d, &t, a->tam, 0);
            uint64_t v = trozo_cargar(&t, a->tam);
            if (a->signo) v = (uint64_t)extiende(v, 8 * a->tam);
            valores[k] = a->x ? v : (uint32_t)v;
        }
    }
    if (a->actualiza) {
        if (a->rn == 31) m->sp = a->base_nueva;
        else m->x[a->rn] = a->base_nueva;
    }
    if (!a->escribe)
        for (int k = 0; k < a->pares; k++)
            if (regs[k] != 31) m->x[regs[k]] = valores[k];
    if (a->estado >= 0 && a->estado != 31) m->x[a->estado] = 0;
    m->pc += 4;
    return 1;
}

/* Desde un trampolín (trampolin_a64.c): sin la FPU ni SIMD. */
static int maquina_trampolin(marco_fallo *m, uint32_t ins, struct acceso *a)
{
    (void)ins;
    return maquina_atiende(m, a, 1);
}

/* El manejador de fallos del hilo (plat_fallos): las instrucciones de A64, siempre en little-endian. */
static uint64_t fallos;

static int maquina_fallo(marco_fallo *m)
{
    if (m->far >= 0x100000000ULL) return 0;
    const volatile uint8_t *p = (const volatile uint8_t *)m->pc;
    uint32_t ins = p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 | (uint32_t)p[3] << 24;
    struct acceso a;
    if (!decodifica(ins, m, &a)) {
        dice("maquina: no sé decodificar la instrucción %08x (en %p, acceso a $%08x)\n", ins, (void *)m->pc,
             (uint32_t)m->far);
        return 0;
    }
    uint64_t sitio = m->pc;
    en_senal = 1;
    pc_visto = (uint32_t)m->x[18];   /* el PC del 68k (Emu68: w18), aproximado dentro de un bloque */
    int r = maquina_atiende(m, &a, 0);
    if (r) {
        fallos++;
        if (traza) mirar_excepciones();
        /* K7: los siguientes, por un trampolín (si pueden ir por él) */
        if (motor_en_codigo(sitio) && !en_trampolines(sitio) &&
            por_trampolin((uint32_t)a.dir, a.tam * a.pares, a.escribe))
            trampolin_poner(sitio, ins, &a);
    }
    en_senal = 0;
    return r;
}

/* --- El gancho de MainLoop --- */

static void gancho(void)
{
    uint32_t r[21];
    motor_maquina_regs(r);
    en_gancho = 1;
    pc_visto = r[16];
    if (motor_maquina_reset()) reiniciar(0);
    uint64_t h = hora();
    if (h >= plazo) {
        plazos++;
        rearmar(h);
    }
    mirar(1, 0, 0);
    mirar_excepciones();
    if (motor_maquina_stop()) {
        /* STOP: la hora salta de plazo en plazo hasta que el nivel de los chips pasa la máscara del SR. */
        paradas++;
        while (!fin && ipl <= ((r[17] >> 8) & 7u) && hora() < limite) {
            if (plazo == UINT64_MAX) {
                dice("maquina: la CPU está en STOP y los chips no tienen nada que hacer\n");
                codigo_fin = 3;
                fin = 1;
                break;
            }
            h = hora();
            if (plazo > h) salto += plazo - h;
            plazos++;
            rearmar(hora());
            mirar(1, 0, 0);
        }
    }
    if (olvidar) {
        olvidar = 0;
        motor_olvidar();
    }
    if (fin || hora() >= limite) motor_maquina_acabar();
    motor_plazo();
    en_gancho = 0;
}

/* Antes de traducir: el PC tiene que ser memoria (la página 0 vale: Emu68 la lee por dashos_dir). */
static int pc_valido(uint32_t pc)
{
    if (pc & 1 || pc >= MEM_LEN) return 0;
    if (pc < PAGINA) return 1;
    enum tipo t = (enum tipo)tipo[pc / PAGINA];
    return t == T_RAM || t == T_CHIP_ESPEJO || t == T_ROM || t == T_OVL;
}

/* Si no lo es, la corrida acaba (en el gancho, al final del bloque que toque traducir). */
static uint32_t pc_perdido(uint32_t pc)
{
    if (!fin) {
        tz("la CPU salta a $%08x, donde no hay memoria", pc);
        dice("maquina: la CPU salta a $%08x, donde no hay memoria\n", pc);
    }
    fin = 1;
    codigo_fin = 3;
    dashos_plazo = 0;
    return leer_mem(ROM + 4, 4) & (MEM_LEN - 1);   /* un bloque de la ROM, hasta el gancho */
}

static void volcar(void)
{
    uint32_t r[21];
    motor_maquina_regs(r);
    dice("maquina: D0-D7 %08x %08x %08x %08x %08x %08x %08x %08x\n", r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7]);
    dice("maquina: A0-A7 %08x %08x %08x %08x %08x %08x %08x %08x\n", r[8], r[9], r[10], r[11], r[12], r[13], r[14],
         r[15]);
    dice("maquina: PC $%06x SR $%04x USP %08x SSP %08x CACR %08x\n", pc_visto, r[17], r[18], r[19], r[20]);
    dice("maquina: %lu fallos, %u sitios reescritos, %lu accesos por un trampolín\n", (unsigned long)fallos,
         chips_reescritos, (unsigned long)chips_tramp_accesos);
}

int maquina_main(int argc, char **argv)
{
    int e = argumentos(argc, argv);
    if (e) return e;
    if (interprete) dice("caja-amiga: --interprete es de RelevoJIT (x86); aquí va el JIT de Emu68\n");

    plat_iniciar();
    llave_mem = plat_compartida(MEM_LEN);
    if (llave_mem <= 0 || plat_reservar(MEM_VA, MEM_LEN) || plat_compartida_poner(llave_mem, 0, MEM_VA, MEM_LEN,
                                                                                  P_ESCRIBIR)) {
        dice("caja-amiga: sin memoria para la máquina\n");
        return 4;
    }
    /* Los 16 MB del 68k (menos los primeros 64 KB, que Linux no deja), para la máquina: si hay algo, no se puede. */
    if (plat_reservar(PAGINA, MEM_LEN - PAGINA)) {
        dice("caja-amiga: hay algo proyectado en los 16 MB del 68k: la máquina no cabe\n");
        return 4;
    }
    mem = (uint8_t *)MEM_VA;
    e = cargar_rom();
    if (e) return e;

    e = motor_iniciar();
    if (e) return e;
    if (plat_fallos(maquina_fallo)) {
        dice("caja-amiga: sin manejador de fallos\n");
        return 4;
    }
    trampolin_maquina = maquina_trampolin;
    motor_maquina(gancho, pc_valido, pc_perdido);
    dashos_baja_fin = PAGINA;
    di("la máquina entera: A500, %u KB de chip RAM, %u KB de slow RAM, ROM de %u KB (%s%s%s), %u s; el JIT de Emu68\n",
       chip_largo >> 10, slow_largo >> 10, (unsigned)(rom_largo >> 10), rom, ext ? ", extensión " : "", ext ? ext : "",
       segundos);

    limite = encender();
    e = meter_df0();
    if (e) return e;
    mapa_inicial();
    olvidar = 0;
    /* Encendido: SSP y PC de las dos primeras palabras largas de la ROM (vistas en 0 por OVL), supervisor y SR $2700. */
    uint32_t ssp = leer_mem(ROM, 4), pc = leer_mem(ROM + 4, 4);
    pc_visto = pc;
    tz("encendido: SSP $%08x, PC $%06x", ssp, pc);
    rearmar(hora());

    uint64_t t0 = plat_ahora_us();
    corriendo = 1;
    motor_arrancar_maquina(pc, ssp);
    int codigo_salida = resumen(codigo_fin, plat_ahora_us() - t0);
    volcar();
    return ventana_acabar(codigo_salida);
}
