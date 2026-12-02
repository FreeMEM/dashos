/*
    DashOS, M1 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux x86 (maquina.h). Un A500 desnudo
    que arranca un Kickstart: el 68000 de RelevoJIT (su JIT o su intérprete) con toda la memoria del Amiga en un
    bloque de 16 MB (los 24 bits del 68000) y los chips de caja/chips (pegamento/src/maquina.rs). Nada de la caja
    nativa: este fichero no usa motor_relevo.c ni caja.c; tiene su propia CPU de RelevoJIT.

    El mapa, la memoria (`mem`, un bloque de 16 MB por encima de 4 GB), los chips, los argumentos y la traza, en
    maquina_comun.c (lo común con la de ARM, maquina_emu68.c).

    El tiempo: la hora de la máquina son los ciclos de 68000 que cuenta RelevoJIT (exactos con el intérprete,
    estimados con el JIT) más lo saltado con la CPU en STOP: entonces la hora salta al siguiente suceso de los chips.
    Como el contador hacia atrás de K8 (motor_relevo.c): cada relevo_run lleva de presupuesto las instrucciones que
    caben hasta el plazo; tras cada acceso a los chips, el plazo y el nivel se recalculan. El IPL de los chips (1 a 6)
    llega al 68000 con relevo_set_ipl: RelevoJIT toma la interrupción con su autovector (25 + nivel - 1) cuando el
    nivel pasa la máscara del SR. RESET (relevo_host.reset) reinicia los chips y los CIA (OVL vuelve a 1); la CPU
    sigue.

    La traza (CAJA_AMIGA_TRAZA=maquina): cada cambio de COLOR00, cada RESET, los accesos a nada, las excepciones del
    68k, los cambios de OVL y lo que hace DF0 (motor y pasos), con la hora. Las excepciones se ven porque con la traza
    la primera página de la chip RAM ($0-$FFFF) pasa a ser del anfitrión: la lectura de un vector (del 2 al 63, una
    palabra larga alineada) es la CPU tomando esa excepción. Una lectura del programa a la tabla de vectores saldría
    igual (los vectores 0 y 1 no se miran: el 1 es AbsExecBase). Las interrupciones (vectores 25 a 30) solo se
    cuentan, y sale la primera de cada nivel.

    Fichero propio de DashOS (MPL-2.0).
*/

#include "maquina_comun.c"
#include "relevo.h"

/* La memoria de código del JIT (plataforma_linux.c), como en motor_relevo.c. */
int caja_codigo_proyectar(void *ctx, size_t tam, void **rw, void **rx);
void caja_codigo_quitar(void *ctx, void *rw, void *rx, size_t tam);
void caja_codigo_escrito(void *ctx, size_t desde, size_t tam);

#define MEM_VA     0x0000000600000000UL   /* el bloque de 16 MB, por encima de 4 GB */
#define TAM_CODIGO (16u << 20)
#define CICLOS_POR_INSTRUCCION_MIN 16      /* para el presupuesto hasta el plazo (motor_relevo.c) */

static relevo_cpu *cpu;
static uint64_t fin_corrida = UINT64_MAX;

static uint64_t hora(void) { return relevo_cycles(cpu) + salto; }
static uint32_t pc_ahora(void) { return relevo_get_regs(cpu)->pc; }

/* Las páginas: la chip RAM y la slow RAM, RELEVO_PAGE_RAM; la ROM, RELEVO_PAGE_ROM; lo demás, del anfitrión (leer y
   escribir, en maquina_comun.c). */
static void motor_pagina(uint32_t p, enum tipo t)
{
    relevo_page_kind k = t == T_RAM ? RELEVO_PAGE_RAM : t == T_ROM ? RELEVO_PAGE_ROM : RELEVO_PAGE_HOST;
    relevo_map(cpu, p * PAGINA, PAGINA, k);
}

/* Con la traza, la primera página de la chip RAM es del anfitrión (las excepciones, vector_leido). */
static void motor_ovl(int ovl)
{
    if (!ovl && traza) poner(0, PAGINA, T_PAGINA0);
    relevo_invalidate(cpu, 0, ROM_LEN);
}

static void motor_nivel(unsigned n) { relevo_set_ipl(cpu, n); }
static void motor_plazo(void) {}

/* N1: lo que escribe el DMA del disco en la chip RAM no lo ve el JIT (no pasa por el 68k): que olvide lo traducido. */
static void motor_dma(uint32_t desde, uint32_t largo) { relevo_invalidate(cpu, desde, largo); }

/* Tras leer o escribir en los chips: los chips nuevos pueden pedir otro nivel o adelantar el plazo. */
static void tras_chips(uint64_t h, int escritura, uint32_t valor, unsigned largo)
{
    rearmar(h);
    if (plazo < fin_corrida) relevo_request_stop(cpu);
    mirar(escritura, valor, largo);
}

/* Si la lectura del vector `n` es la CPU tomando la excepción: el marco ya está en la pila de supervisor (el 68000:
   SR y PC; en los errores de bus y de dirección, el marco largo, con SR en +8 y PC en +10). El SR guardado tiene la
   misma máscara que el actual (solo las interrupciones la cambian, y después de leer el vector) y el PC guardado es el
   que corresponde: el de ahora (TRAP, CHK, división por cero, traza, interrupciones) o el de la instrucción, 2 bytes
   antes (ilegal, privilegio, líneas A y F). En un error de bus o de dirección no se mira el PC. Una lectura del
   programa a la tabla de vectores casi nunca encaja en las dos cosas. */
static int es_excepcion(unsigned n, const relevo_regs *r)
{
    if (!(r->sr & RELEVO_SR_S)) return 0;
    uint32_t sp = r->a[7];
    int largo = n == 2 || n == 3;
    uint32_t sr = leer_mem(sp + (largo ? 8 : 0), 2);
    if ((sr ^ r->sr) & RELEVO_SR_IPL) return 0;
    if (largo) return 1;
    uint32_t pc = leer_mem(sp + 2, 4);
    return pc == (r->pc & 0xFFFFFF) || pc == ((r->pc - 2) & 0xFFFFFF) || pc == r->pc;
}

static void vector_leido(uint32_t dir)
{
    unsigned n = dir / 4;
    relevo_regs *r = relevo_get_regs(cpu);
    if (!es_excepcion(n, r)) return;
    if (n >= 25 && n <= 30) {
        if (interrupciones[n - 24]++ == 0) tz("interrupción de nivel %u (la primera)", n - 24);
        return;
    }
    excepciones++;
    const char *nombre = n < sizeof nombre_vector / sizeof *nombre_vector ? nombre_vector[n] : 0;
    if (nombre) tz("excepción %u (%s), SR $%04x", n, nombre, r->sr);
    else if (n >= 32 && n < 48) tz("excepción %u (TRAP #%u), SR $%04x", n, n - 32, r->sr);
    else tz("excepción %u, SR $%04x", n, r->sr);
}

/* --- La CPU --- */

static const relevo_code_memory codigo = {
    .size = TAM_CODIGO,
    .map = caja_codigo_proyectar,
    .unmap = caja_codigo_quitar,
    .end_write = caja_codigo_escrito,
};

static void volcar(void)
{
    relevo_regs *r = relevo_get_regs(cpu);
    dice("maquina: D0-D7 %08x %08x %08x %08x %08x %08x %08x %08x\n", r->d[0], r->d[1], r->d[2], r->d[3], r->d[4],
         r->d[5], r->d[6], r->d[7]);
    dice("maquina: A0-A7 %08x %08x %08x %08x %08x %08x %08x %08x\n", r->a[0], r->a[1], r->a[2], r->a[3], r->a[4],
         r->a[5], r->a[6], r->a[7]);
    dice("maquina: PC $%06x SR $%04x USP %08x SSP %08x\n", r->pc, r->sr, r->usp, r->isp);
}

int maquina_main(int argc, char **argv)
{
    int e = argumentos(argc, argv);
    if (e) return e;

    plat_iniciar();
    if (plat_memoria(MEM_VA, MEM_LEN, P_ESCRIBIR) <= 0) {
        dice("caja-amiga: sin memoria para la máquina\n");
        return 4;
    }
    mem = (uint8_t *)MEM_VA;
    e = cargar_rom();
    if (e) return e;

    relevo_config cfg = { 0 };
    cfg.model = RELEVO_68000;
    cfg.fpu = RELEVO_FPU_NONE;
    cfg.engine = interprete ? RELEVO_ENGINE_INTERP : RELEVO_ENGINE_JIT;
    cfg.code_memory = interprete ? 0 : &codigo;
    cfg.memory = mem;
    cfg.memory_size = MEM_LEN;
    cfg.host.read = leer;
    cfg.host.write = escribir;
    cfg.host.reset = reiniciar;
    cpu = relevo_create(&cfg);
    if (!cpu) {
        dice("caja-amiga: RelevoJIT no arranca\n");
        return 2;
    }
    di("la máquina entera: A500, %u KB de chip RAM, %u KB de slow RAM, ROM de %u KB (%s%s%s), %u s; %s\n",
       chip_largo >> 10, slow_largo >> 10, (unsigned)(rom_largo >> 10), rom, ext ? ", extensión " : "", ext ? ext : "",
       segundos, interprete ? "el intérprete de RelevoJIT" : "el JIT de RelevoJIT");

    uint64_t limite = encender();
    e = meter_df0();
    if (e) return e;
    mapa_inicial();
    /* Encendido: SSP y PC de las dos primeras palabras largas de la ROM (vistas en 0 por OVL), supervisor y SR $2700. */
    relevo_reset(cpu);
    tz("encendido: SSP $%08x, PC $%06x", relevo_get_regs(cpu)->a[7], relevo_get_regs(cpu)->pc);
    rearmar(hora());

    uint64_t t0 = plat_ahora_us();
    int codigo_salida = 0;
    for (;;) {
        uint64_t ahora = hora();
        if (ahora >= limite) break;
        if (ahora >= plazo) {
            plazos++;
            rearmar(ahora);
            mirar(1, 0, 0);
        }
        uint64_t n = plazo > ahora ? (plazo - ahora) / CICLOS_POR_INSTRUCCION_MIN : 0;
        if (n == 0) n = 1;
        if (n > (1u << 22)) n = 1u << 22;
        fin_corrida = plazo;
        relevo_status st = relevo_run(cpu, n);
        if (st == RELEVO_STOPPED) {
            /* STOP: la hora salta al siguiente suceso; si los chips piden un nivel que pasa la máscara, la CPU sigue. */
            paradas++;
            ahora = hora();
            if (plazo == UINT64_MAX) {
                dice("maquina: la CPU está en STOP y los chips no tienen nada que hacer\n");
                codigo_salida = 3;
                break;
            }
            if (plazo > ahora) salto += plazo - ahora;
            plazos++;
            rearmar(hora());
            mirar(1, 0, 0);
        } else if (st == RELEVO_HALTED) {
            tz("la CPU se para (doble error de bus o de dirección)");
            dice("maquina: la CPU se paró (doble error de bus o de dirección)\n");
            codigo_salida = 3;
            break;
        } else if (st != RELEVO_BUDGET && st != RELEVO_HOST_STOP) {
            dice("maquina: RelevoJIT acabó con %u\n", (unsigned)st);
            codigo_salida = 3;
            break;
        }
    }
    codigo_salida = resumen(codigo_salida, plat_ahora_us() - t0);
    volcar();
    return ventana_acabar(codigo_salida);
}
