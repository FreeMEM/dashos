/*
    DashOS, M1 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux x86 (maquina.h). Un A500 desnudo
    que arranca un Kickstart: el 68000 de RelevoJIT (su JIT o su intérprete) con toda la memoria del Amiga en un
    bloque de 16 MB (los 24 bits del 68000) y los chips de caja/chips (pegamento/src/maquina.rs). Nada de la caja
    nativa: este fichero no usa motor_relevo.c ni caja.c; tiene su propia CPU de RelevoJIT.

    El mapa (A500 sin ampliaciones; del Hardware Reference Manual y, para lo que no está, de Memory.cpp de vAmiga,
    MPL-2.0, `updateCpuMemSrcTable` con la placa de un A500; solo se toma el mapa, sin código):
    - $000000: chip RAM, 512 KB (o 1 MB con --chip 1024), repetida hasta $1FFFFF. Con OVL (CIA-A, PA0), los primeros
      512 KB leen la ROM y lo escrito se pierde (como vAmiga).
    - $200000-$9FFFFF: nada.
    - $A00000-$BEFFFF: los CIA otra vez (la dirección se toma en $BFxxxx). $BF0000: los CIA.
    - $C00000-$D7FFFF: "slow RAM" (512 KB desde $C00000 con --slow 512); lo que no es RAM, los registros de los
      chips otra vez (el registro es la dirección & $1FE). $D80000-$DBFFFF y $DE0000-$DFFFFF: los registros de los
      chips. $DC0000: el reloj, que el A500 no tiene: lee $40 en las direcciones impares (lo que vAmiga dice leer en su
      A500) y 0 en las pares. $DD0000: nada.
    - $E00000-$E7FFFF: la ROM otra vez; con una ROM de extensión (M3: la de AROS), la extensión. $E80000: la
      autoconfiguración, sin placas: lee $FF. $E90000-$F7FFFF: nada.
    - $F80000-$FFFFFF: la ROM (una de 256 KB, dos veces).
    "Nada" lee 0 y no escribe (en el A500 no hay error de bus; vAmiga deja elegir entre el último valor del bus, 0 y
    $FF: aquí, 0). Con CAJA_AMIGA_TRAZA=maquina, cada acceso a nada (las primeras veces de cada dirección) sale en la
    traza, como los de los registros que los chips no imitan.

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

    M3: la ROM de AROS. Son dos ficheros de 512 KB, la principal ($F80000) y la de extensión ($E00000): --ext da la
    segunda, como kickstart_ext_file en FS-UAE (el oráculo toma así los mismos dos ficheros). También vale un fichero
    de 1 MB con las dos juntas, la extensión primero (la forma en que se juntan para quien carga una sola ROM).
    Sin ROM, --maquina toma la de AROS de la caché de tools/rom_aros.sh ($DASHOS_ROM_AROS o ~/.cache/dashos-rom-aros:
    aros-rom.bin y aros-ext.bin). La extensión es memoria de solo lectura en $E00000-$E7FFFF; en el A500 ahí se ve la
    ROM otra vez (vAmiga, Memory.cpp), y una placa con la ROM de extensión la tapa (como el CDTV o el A1000 con su
    WCS: el manual no lo cuenta).
    El puerto serie (caja/chips, uart.rs): AROS escribe su registro por ahí. Con CAJA_AMIGA_TRAZA=serie sale por la
    traza, línea a línea; con --serie fichero, en un fichero al acabar.

    Fichero propio de DashOS (MPL-2.0).
*/

#include <stdint.h>
#include <stdarg.h>
#include "caja.h"
#include "maquina.h"
#include "motor.h"
#include "plataforma.h"
#include "relevo.h"
#include "support.h"

const char *plat_entorno(const char *nombre);   /* caja_linux.c */

/* --- Los chips de la máquina (pegamento/src/maquina.rs) --- */

struct estado_maquina {
    uint64_t nadie, df0_pasos;
    uint32_t ultimo_nadie, ovl, color00, led, df0_cilindro, df0_motor;
    uint32_t colores[3], bplcon0;
    uint64_t cuadros;
    uint32_t capturas, capturas_fallidas;
    uint64_t huella;
    uint32_t captura_larga;
};
void caja_maquina_encender(uint8_t *ram, size_t largo, uint64_t hora);
void caja_maquina_reiniciar(uint64_t hora);
uint32_t caja_maquina_leer(uint32_t dir, uint32_t tam, uint64_t hora);
void caja_maquina_escribir(uint32_t dir, uint32_t valor, uint32_t tam, uint64_t hora);
struct caja_plazo caja_maquina_plazo(uint64_t hora);
void caja_maquina_estado(struct estado_maquina *e);
int caja_maquina_captura(uint64_t cuadro, const char *ruta);
int caja_maquina_guardar(const char *ruta, const void *datos, size_t largo);
size_t caja_maquina_serie(uint8_t *buf, size_t largo);

/* La memoria de código del JIT (plataforma_linux.c), como en motor_relevo.c. */
int caja_codigo_proyectar(void *ctx, size_t tam, void **rw, void **rx);
void caja_codigo_quitar(void *ctx, void *rw, void *rx, size_t tam);
void caja_codigo_escrito(void *ctx, size_t desde, size_t tam);

/* --- El mapa --- */

#define MEM_VA     0x0000000600000000UL   /* el bloque de 16 MB, por encima de 4 GB */
#define MEM_LEN    0x01000000u
#define PAGINAS    (MEM_LEN / RELEVO_PAGE_SIZE)
#define ROM        0x00F80000u
#define ROM_LEN    0x00080000u
#define ROM_ESPEJO 0x00E00000u
#define SLOW       0x00C00000u
#define RELOJ      7093790u                /* ciclos de 68000 por segundo, PAL */
#define TAM_CODIGO (16u << 20)
#define CICLOS_POR_INSTRUCCION_MIN 16      /* para el presupuesto hasta el plazo (motor_relevo.c) */

enum tipo {
    T_NADA = 0,
    T_RAM,          /* chip RAM o slow RAM, directa */
    T_ROM,          /* directa, de solo lectura */
    T_CHIP_ESPEJO,  /* la chip RAM otra vez */
    T_OVL,          /* la ROM tapando la chip RAM */
    T_PAGINA0,      /* la primera página de la chip RAM, del anfitrión para ver los vectores (traza) */
    T_CIA,
    T_CUSTOM,
    T_RELOJ,
    T_AUTOCONF,
};
static const char *const nombre_tipo[] = { "nada", "RAM", "ROM", "chip RAM (espejo)", "ROM sobre la chip RAM",
                                           "página 0", "CIA", "chips", "reloj (no hay)", "autoconfiguración" };

static uint8_t *mem;
static relevo_cpu *cpu;
static uint8_t tipo[PAGINAS];
static uint32_t chip_largo = 512u << 10, slow_largo;
static int traza, traza_blit, traza_custom, traza_serie;

/* M3: lo que sale por el puerto serie: para la traza, la línea en curso; para --serie, todo (hasta SERIE_MAX). */
#define SERIE_MAX (1u << 20)
static char serie_linea[160];
static unsigned serie_largo_linea;
static uint8_t serie_todo[SERIE_MAX];
static size_t serie_n;
static uint64_t serie_bytes;

/* El tiempo y las interrupciones. */
static uint64_t salto;                      /* lo saltado con la CPU en STOP */
static uint64_t plazo = UINT64_MAX, fin_corrida = UINT64_MAX;
static unsigned ipl;
static uint64_t plazos, paradas, reinicios, interrupciones[8], excepciones;

static uint64_t hora(void) { return relevo_cycles(cpu) + salto; }

/* --- La traza --- */

static char tlinea[256];
static int tlargo;

static void tvaciar(void)
{
    if (tlargo) plat_error(tlinea, (size_t)tlargo);
    tlargo = 0;
}

static void tpon(void *d, char c)
{
    (void)d;
    tlinea[tlargo++] = c;
    if (c == '\n' || tlargo == (int)sizeof tlinea) tvaciar();
}

/* Por la salida de errores, siempre (no solo con -v). */
static void dice(const char *f, ...)
{
    va_list v;
    va_start(v, f);
    vkprintf_pc(tpon, 0, f, v);
    va_end(v);
    tvaciar();
}

/* Una línea de la traza: la hora (segundos de la máquina y ciclos) y el PC. */
static void tz(const char *f, ...)
{
    if (!traza) return;
    uint64_t h = hora();
    dice("maquina: [%4u.%06u s, %10lu] PC $%06x ", (unsigned)(h / RELOJ), (unsigned)(h % RELOJ * 1000000 / RELOJ),
         (unsigned long)h, relevo_get_regs(cpu)->pc & 0xFFFFFF);
    va_list v;
    va_start(v, f);
    vkprintf_pc(tpon, 0, f, v);
    va_end(v);
    tpon(0, '\n');
}

/* Los accesos a nada (fuera de los chips, y los de los chips que no se imitan): cuántos de cada dirección. Cada una
   sale en la traza sus primeras NADIE_DICHAS veces; al acabar, todas con su cuenta. */
#define NADIE_MAX 128
#define NADIE_DICHAS 3
static struct { uint32_t dir; uint8_t escritura, tipo; uint64_t veces; } nadie[NADIE_MAX];
static int nadie_n;
static uint64_t nadie_total, nadie_sin_sitio;

static void a_nadie(uint32_t dir, int escritura, enum tipo t, uint32_t valor, unsigned largo)
{
    nadie_total++;
    /* Los registros de los chips, uno a uno; las zonas de memoria, por páginas de 64 KB (el Kickstart las recorre). */
    uint32_t clave = t == T_CUSTOM ? dir : dir & ~(RELEVO_PAGE_SIZE - 1);
    int i = 0;
    while (i < nadie_n && !(nadie[i].dir == clave && nadie[i].escritura == escritura)) i++;
    if (i == nadie_n) {
        if (nadie_n == NADIE_MAX) {
            nadie_sin_sitio++;
            return;
        }
        nadie[i].dir = clave;
        nadie[i].escritura = (uint8_t)escritura;
        nadie[i].tipo = (uint8_t)t;
        nadie[i].veces = 0;
        nadie_n++;
    }
    if (++nadie[i].veces <= NADIE_DICHAS) {
        if (!largo)
            tz("nadie: el Copper escribe en $%06x (%s)", dir, nombre_tipo[t]);
        else if (escritura)
            tz("nadie: escribe $%x (%u bytes) en $%06x (%s)", valor, largo, dir, nombre_tipo[t]);
        else
            tz("nadie: lee %u bytes de $%06x (%s)", largo, dir, nombre_tipo[t]);
    }
}

/* --- La memoria del bloque, en el orden del 68k --- */

static uint32_t leer_mem(uint32_t a, unsigned largo)
{
    uint32_t v = 0;
    for (unsigned i = 0; i < largo; i++) v = v << 8 | mem[(a + i) & (MEM_LEN - 1)];
    return v;
}

static void escribir_mem(uint32_t a, uint32_t v, unsigned largo)
{
    for (unsigned i = 0; i < largo; i++) mem[(a + i) & (MEM_LEN - 1)] = (uint8_t)(v >> (8 * (largo - 1 - i)));
}

/* --- El mapa de páginas --- */

static void poner(uint32_t desde, uint32_t hasta, enum tipo t)
{
    for (uint32_t p = desde / RELEVO_PAGE_SIZE; p < hasta / RELEVO_PAGE_SIZE; p++) {
        tipo[p] = (uint8_t)t;
        relevo_page_kind k = t == T_RAM ? RELEVO_PAGE_RAM : t == T_ROM ? RELEVO_PAGE_ROM : RELEVO_PAGE_HOST;
        relevo_map(cpu, p * RELEVO_PAGE_SIZE, RELEVO_PAGE_SIZE, k);
    }
}

/* OVL: los primeros 512 KB, la ROM o la chip RAM (con la traza, la primera página del anfitrión). */
static int ovl_puesto = -1;

static void mapear_ovl(int ovl)
{
    if (ovl == ovl_puesto) return;
    ovl_puesto = ovl;
    if (ovl) poner(0, ROM_LEN, T_OVL);
    else {
        poner(0, ROM_LEN, T_RAM);
        if (traza) poner(0, RELEVO_PAGE_SIZE, T_PAGINA0);
    }
    relevo_invalidate(cpu, 0, ROM_LEN);
}

static void mapa_inicial(void)
{
    poner(0, 0x200000, T_CHIP_ESPEJO);
    poner(0, chip_largo, T_RAM);
    poner(0x200000, 0xA00000, T_NADA);
    poner(0xA00000, 0xC00000, T_CIA);
    poner(0xC00000, 0xD80000, T_CUSTOM);
    if (slow_largo) poner(SLOW, SLOW + slow_largo, T_RAM);
    poner(0xD80000, 0xDC0000, T_CUSTOM);
    poner(0xDC0000, 0xDD0000, T_RELOJ);
    poner(0xDD0000, 0xDE0000, T_NADA);
    poner(0xDE0000, 0xE00000, T_CUSTOM);
    poner(ROM_ESPEJO, ROM_ESPEJO + ROM_LEN, T_ROM);
    poner(0xE80000, 0xE90000, T_AUTOCONF);
    poner(0xE90000, ROM, T_NADA);
    poner(ROM, MEM_LEN, T_ROM);
    ovl_puesto = -1;
    mapear_ovl(1);
}

/* --- Los chips: tras cada acceso, el plazo, el nivel, OVL y la traza --- */

static struct estado_maquina visto;

static void rearmar(uint64_t h)
{
    struct caja_plazo p = caja_maquina_plazo(h);
    plazo = p.siguiente;
    if (p.ipl != ipl) {
        ipl = p.ipl;
        relevo_set_ipl(cpu, ipl);
    }
}

static void serie_sacar(void)
{
    uint8_t b[256];
    size_t n;
    while ((n = caja_maquina_serie(b, sizeof b)) > 0) {
        serie_bytes += n;
        for (size_t i = 0; i < n; i++) {
            if (serie_n < SERIE_MAX) serie_todo[serie_n++] = b[i];
            if (!traza_serie) continue;
            char c = (char)b[i];
            if (c == '\r') continue;
            if (c != '\n' && serie_largo_linea < sizeof serie_linea - 1) {
                serie_linea[serie_largo_linea++] = c >= ' ' && c < 127 ? c : '.';
                continue;
            }
            serie_linea[serie_largo_linea] = 0;
            tz("serie: %s", serie_linea);
            serie_largo_linea = 0;
        }
    }
}

static void mirar(int escritura, uint32_t valor, unsigned largo)
{
    struct estado_maquina e;
    caja_maquina_estado(&e);
    serie_sacar();
    if (e.ovl != visto.ovl) {
        tz("OVL a %u: %s en $000000", e.ovl, e.ovl ? "la ROM" : "la chip RAM");
        mapear_ovl((int)e.ovl);
    }
    /* M2: cada captura, con su huella, siempre (la prueba la mira). */
    if (e.capturas != visto.capturas) {
        dice("maquina: cuadro %lu guardado, huella %016lx\n", (unsigned long)e.cuadros, (unsigned long)e.huella);
        /* M3: con entrelazado (BPLCON0, LACE), qué campo es: el del cuadro largo (313 líneas) o el del corto. */
        if (e.bplcon0 & 4)
            dice("maquina: cuadro %lu: campo %s (entrelazado)\n", (unsigned long)e.cuadros,
                 e.captura_larga ? "largo" : "corto");
    }
    if (e.capturas_fallidas != visto.capturas_fallidas)
        dice("maquina: cuadro %lu: no se pudo guardar la captura\n", (unsigned long)e.cuadros);
    if (traza) {
        if (e.color00 != visto.color00) tz("COLOR00 $%03x", e.color00);
        if (e.nadie > visto.nadie) a_nadie(e.ultimo_nadie, escritura, T_CUSTOM, valor, largo);
        if (e.df0_motor != visto.df0_motor) tz("DF0: motor %s", e.df0_motor ? "en marcha" : "parado");
        if (e.df0_pasos != visto.df0_pasos) tz("DF0: paso, cilindro %u", e.df0_cilindro);
        if (e.led != visto.led) tz("LED %s", e.led ? "encendido" : "apagado");
    }
    visto = e;
}

/* Tras leer o escribir en los chips: los chips nuevos pueden pedir otro nivel o adelantar el plazo. */
static void tras_chips(uint64_t h, int escritura, uint32_t valor, unsigned largo)
{
    rearmar(h);
    if (plazo < fin_corrida) relevo_request_stop(cpu);
    mirar(escritura, valor, largo);
}

static uint32_t chips_leer(uint32_t dir, unsigned largo)
{
    uint64_t h = hora();
    uint32_t v = caja_maquina_leer(dir, largo, h);
    tras_chips(h, 0, 0, largo);
    return v;
}

/* M2: con CAJA_AMIGA_TRAZA=blit, cada blit del 68k (al escribir BLTSIZE) con sus registros, que se guardan aquí según
   los escribe el 68k (los registros del Blitter son de solo escritura). Lo que escribe el Copper no se ve. */
static uint16_t blit_reg[0x40];   /* $DFF040-$DFF07E, por palabras */

static void blit_visto(uint32_t dir, uint32_t v, unsigned largo)
{
    uint32_t r = dir & 0x1FF;
    if (largo == 4) {
        blit_visto(dir, v >> 16, 2);
        blit_visto(dir + 2, v & 0xFFFF, 2);
        return;
    }
    if (largo != 2 || r < 0x40 || r >= 0x80) return;
    blit_reg[(r - 0x40) / 2] = (uint16_t)v;
    if (r != 0x58) return;
#define BR(x) blit_reg[((x) - 0x40) / 2]
    uint32_t h = v >> 6 ? v >> 6 : 1024, w = v & 63 ? v & 63 : 64;
    tz("blit %ux%u CON0 $%04x CON1 $%04x FWM $%04x LWM $%04x A $%05x B $%05x C $%05x D $%05x "
       "MOD A %d B %d C %d D %d DAT A $%04x B $%04x C $%04x",
       w, h, BR(0x40), BR(0x42), BR(0x44), BR(0x46), (uint32_t)BR(0x50) << 16 | BR(0x52),
       (uint32_t)BR(0x4C) << 16 | BR(0x4E), (uint32_t)BR(0x48) << 16 | BR(0x4A), (uint32_t)BR(0x54) << 16 | BR(0x56),
       (int16_t)BR(0x64), (int16_t)BR(0x62), (int16_t)BR(0x60), (int16_t)BR(0x66), BR(0x74), BR(0x72), BR(0x70));
#undef BR
}

static void chips_escribir(uint32_t dir, uint32_t v, unsigned largo)
{
    uint64_t h = hora();
    if (traza_blit) blit_visto(dir, v, largo);
    if (traza_custom && (dir & 0xFFF000) == 0xDFF000 && ((dir & 0x1FF) < 0x40 || (dir & 0x1FF) >= 0x80) &&
        (dir & 0x1FE) != 0x9A && (dir & 0x1FE) != 0x9C)
        tz("chips: escribe $%x (%u bytes) en $%03x", v, largo, dir & 0x1FF);
    caja_maquina_escribir(dir, v, largo, h);
    tras_chips(h, 1, v, largo);
}

/* Las direcciones de los chips, en las que los entienden (caja/chips: $BFxxxx y $DFF000-$DFF1FF). */
static uint32_t dir_cia(uint32_t dir) { return 0x00BF0000u | (dir & 0xFFFF); }
static uint32_t dir_custom(uint32_t dir) { return 0x00DFF000u | (dir & 0x1FF); }

static const char *const nombre_vector[] = {
    [2] = "error de bus", [3] = "error de dirección", [4] = "instrucción ilegal", [5] = "división por cero",
    [6] = "CHK", [7] = "TRAPV", [8] = "violación de privilegio", [9] = "traza", [10] = "línea A", [11] = "línea F",
    [24] = "interrupción espuria", [31] = "interrupción de nivel 7",
};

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

static uint32_t leer(void *ctx, uint32_t dir, unsigned largo)
{
    (void)ctx;
    dir &= MEM_LEN - 1;
    enum tipo t = (enum tipo)tipo[dir / RELEVO_PAGE_SIZE];
    switch (t) {
    case T_OVL: return leer_mem(ROM + (dir & (ROM_LEN - 1)), largo);
    case T_CHIP_ESPEJO: return leer_mem(dir & (chip_largo - 1), largo);
    case T_PAGINA0:
        if (largo == 4 && dir >= 8 && dir < 0x100 && !(dir & 3)) vector_leido(dir);
        return leer_mem(dir, largo);
    case T_CIA: return chips_leer(dir_cia(dir), largo);
    case T_CUSTOM: return chips_leer(dir_custom(dir), largo);
    case T_RELOJ: {
        uint32_t v = 0;
        for (unsigned i = 0; i < largo; i++) v = v << 8 | ((dir + i) & 1 ? 0x40 : 0);
        a_nadie(dir, 0, t, 0, largo);
        return v;
    }
    case T_AUTOCONF:
        a_nadie(dir, 0, t, 0, largo);
        return largo == 4 ? 0xFFFFFFFFu : (1u << (8 * largo)) - 1;
    default:
        a_nadie(dir, 0, t, 0, largo);
        return 0;
    }
}

static void escribir(void *ctx, uint32_t dir, uint32_t v, unsigned largo)
{
    (void)ctx;
    dir &= MEM_LEN - 1;
    enum tipo t = (enum tipo)tipo[dir / RELEVO_PAGE_SIZE];
    switch (t) {
    case T_CHIP_ESPEJO: escribir_mem(dir & (chip_largo - 1), v, largo); return;
    case T_PAGINA0: escribir_mem(dir, v, largo); return;
    case T_CIA: chips_escribir(dir_cia(dir), v, largo); return;
    case T_CUSTOM: chips_escribir(dir_custom(dir), v, largo); return;
    default: a_nadie(dir, 1, t, v, largo); return;
    }
}

/* RESET: los chips y los CIA, como al encender (OVL a 1); la CPU sigue. */
static void reiniciar(void *ctx)
{
    (void)ctx;
    uint64_t h = hora();
    reinicios++;
    tz("RESET");
    caja_maquina_reiniciar(h);
    rearmar(h);
    mirar(1, 0, 0);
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

static int numero(const char *s, uint32_t *v)
{
    uint32_t n = 0;
    if (!*s) return 0;
    for (; *s; s++) {
        if (*s < '0' || *s > '9') return 0;
        n = n * 10 + (uint32_t)(*s - '0');
    }
    *v = n;
    return 1;
}

static int igual(const char *a, const char *b)
{
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

static int contiene(const char *s, const char *p)
{
    for (; s && *s; s++) {
        const char *a = s, *b = p;
        while (*b && *a == *b) a++, b++;
        if (!*b) return 1;
    }
    return 0;
}

static int uso(void)
{
    dice("uso: caja-amiga [-v] --maquina [<rom> [--ext <rom>]] [--chip 512|1024] [--slow 0|512] [--segundos N]\n");
    dice("                [--interprete] [--captura N fichero.png]... [--capturas N1,N2,... prefijo]\n");
    dice("                [--volcado fichero] [--serie fichero]\n");
    dice("  arranca la ROM (un Kickstart de 256 o 512 KB) en un A500 sin ampliaciones; DF0 sin disco\n");
    dice("  --ext: la ROM de extensión (512 KB, en $E00000), como la de AROS; o una ROM de 1 MB con las dos\n");
    dice("  sin ROM: la de AROS, de la caché de tools/rom_aros.sh ($DASHOS_ROM_AROS o ~/.cache/dashos-rom-aros)\n");
    dice("  --serie: lo que sale por el puerto serie, al acabar, en un fichero\n");
    dice("  --captura: la imagen de Denise (752 x 286) del cuadro N (1 es el primero) como PNG\n");
    dice("  --capturas: los cuadros N1, N2... en <prefijo>N1.png, <prefijo>N2.png...\n");
    dice("  --volcado: la chip RAM al acabar, tal cual (para mirar; lo que hay la ha escrito la ROM: fuera de git)\n");
    dice("  CAJA_AMIGA_TRAZA=maquina: COLOR00, RESET, accesos a nada, excepciones y DF0, con la hora\n");
    dice("  CAJA_AMIGA_TRAZA=blit / custom: además, cada blit / cada escritura del 68k en los chips\n");
    dice("  CAJA_AMIGA_TRAZA=serie: lo que sale por el puerto serie, línea a línea\n");
    return 2;
}

/* M2: las capturas pedidas (--captura y --capturas), hasta CAPTURAS_MAX. Las rutas de --capturas se hacen aquí. */
#define CAPTURAS_MAX 256
static struct { uint32_t cuadro; const char *ruta; } capturas[CAPTURAS_MAX];
static int capturas_n;
static char rutas[CAPTURAS_MAX][512];

static int pedir_captura(uint32_t cuadro, const char *ruta)
{
    if (capturas_n == CAPTURAS_MAX || cuadro == 0) return 0;
    capturas[capturas_n].cuadro = cuadro;
    capturas[capturas_n].ruta = ruta;
    capturas_n++;
    return 1;
}

/* "N1,N2,..." con el prefijo: <prefijo>N.png por cada uno. */
static int pedir_capturas(const char *lista, const char *prefijo)
{
    while (*lista) {
        if (capturas_n == CAPTURAS_MAX) return 0;
        char *r = rutas[capturas_n];
        int k = 0;
        for (const char *p = prefijo; *p; p++) {
            if (k == 490) return 0;
            r[k++] = *p;
        }
        uint32_t n = 0;
        const char *a = lista;
        while (*lista >= '0' && *lista <= '9' && lista - a < 9) {
            n = n * 10 + (uint32_t)(*lista - '0');
            r[k++] = *lista++;
        }
        if (lista == a || (*lista && *lista != ',')) return 0;
        if (*lista) lista++;
        r[k++] = '.', r[k++] = 'p', r[k++] = 'n', r[k++] = 'g', r[k] = 0;
        if (!pedir_captura(n, r)) return 0;
    }
    return 1;
}

/* M3: las rutas de la ROM de AROS en la caché de tools/rom_aros.sh. 1 si se pueden hacer (no mira si están). */
static char ruta_rom_aros[512], ruta_ext_aros[512];

static int juntar(char *d, size_t max, const char *a, const char *b)
{
    size_t k = 0;
    for (const char *p = a; *p; p++) {
        if (k + 1 >= max) return 0;
        d[k++] = *p;
    }
    for (const char *p = b; *p; p++) {
        if (k + 1 >= max) return 0;
        d[k++] = *p;
    }
    d[k] = 0;
    return 1;
}

static int rom_aros(void)
{
    const char *dir = plat_entorno("DASHOS_ROM_AROS");
    char base[400];
    if (dir && *dir) {
        if (!juntar(base, sizeof base, dir, "/")) return 0;
    } else {
        const char *home = plat_entorno("HOME");
        if (!home || !juntar(base, sizeof base, home, "/.cache/dashos-rom-aros/")) return 0;
    }
    return juntar(ruta_rom_aros, sizeof ruta_rom_aros, base, "aros-rom.bin") &&
           juntar(ruta_ext_aros, sizeof ruta_ext_aros, base, "aros-ext.bin");
}

int maquina_main(int argc, char **argv)
{
    const char *rom = 0, *ext = 0, *volcado = 0, *serie = 0;
    int de_la_cache = 0;
    uint32_t segundos = 10, kb;
    int interprete = 0;
    for (int i = 1; i < argc; i++) {
        if (igual(argv[i], "--chip") && i + 1 < argc && numero(argv[i + 1], &kb) && (kb == 512 || kb == 1024)) {
            chip_largo = kb << 10;
            i++;
        } else if (igual(argv[i], "--slow") && i + 1 < argc && numero(argv[i + 1], &kb) && (kb == 0 || kb == 512)) {
            slow_largo = kb << 10;
            i++;
        } else if (igual(argv[i], "--segundos") && i + 1 < argc && numero(argv[i + 1], &segundos)) {
            i++;
        } else if (igual(argv[i], "--captura") && i + 2 < argc && numero(argv[i + 1], &kb) &&
                   pedir_captura(kb, argv[i + 2])) {
            i += 2;
        } else if (igual(argv[i], "--capturas") && i + 2 < argc && pedir_capturas(argv[i + 1], argv[i + 2])) {
            i += 2;
        } else if (igual(argv[i], "--volcado") && i + 1 < argc) {
            volcado = argv[++i];
        } else if (igual(argv[i], "--ext") && i + 1 < argc) {
            ext = argv[++i];
        } else if (igual(argv[i], "--serie") && i + 1 < argc) {
            serie = argv[++i];
        } else if (igual(argv[i], "--interprete")) {
            interprete = 1;
        } else if (!rom && argv[i][0] != '-') {
            rom = argv[i];
        } else {
            return uso();
        }
    }
    if (ext && !rom) return uso();
    if (!rom) {
        /* M3: la ROM de AROS de la caché. */
        if (!rom_aros()) {
            dice("caja-amiga: sin ROM, y no se sabe dónde está la caché de la de AROS (falta HOME)\n");
            return 2;
        }
        rom = ruta_rom_aros;
        ext = ruta_ext_aros;
        de_la_cache = 1;
    }
    traza = contiene(plat_entorno("CAJA_AMIGA_TRAZA"), "maquina");
    traza_blit = contiene(plat_entorno("CAJA_AMIGA_TRAZA"), "blit");
    traza_custom = contiene(plat_entorno("CAJA_AMIGA_TRAZA"), "custom");
    traza_serie = contiene(plat_entorno("CAJA_AMIGA_TRAZA"), "serie");
    if (traza_blit || traza_custom || traza_serie) traza = 1;

    plat_iniciar();
    if (plat_memoria(MEM_VA, MEM_LEN, P_ESCRIBIR) <= 0) {
        dice("caja-amiga: sin memoria para la máquina\n");
        return 4;
    }
    mem = (uint8_t *)MEM_VA;
    /* Se lee en la chip RAM (cabe un byte más, para ver si es más larga) y se lleva a su sitio. Una de 1 MB son las
       dos: la extensión ($E00000) y la principal ($F80000). */
    long largo = plat_fichero_leer(rom, mem, 2 * ROM_LEN + 1);
    if (largo == (long)(2 * ROM_LEN) && !ext) {
        memcpy(mem + ROM_ESPEJO, mem, ROM_LEN);
        memcpy(mem + ROM, mem + ROM_LEN, ROM_LEN);
    } else if (largo == (long)ROM_LEN || largo == (long)(ROM_LEN / 2)) {
        memcpy(mem + ROM, mem, (size_t)largo);
        if (largo == (long)(ROM_LEN / 2)) memcpy(mem + ROM + ROM_LEN / 2, mem, ROM_LEN / 2);
        memcpy(mem + ROM_ESPEJO, mem + ROM, ROM_LEN);
    } else {
        dice("caja-amiga: %s: %s\n", rom,
             largo < 0 ? "no se puede leer" : "una ROM tiene que medir 256 o 512 KB (o 1 MB, con la extensión)");
        if (de_la_cache) dice("caja-amiga: sin ROM se usa la de AROS; la baja tools/rom_aros.sh\n");
        return 2;
    }
    if (ext) {
        long l = plat_fichero_leer(ext, mem, ROM_LEN + 1);
        if (l != (long)ROM_LEN) {
            dice("caja-amiga: %s: %s\n", ext, l < 0 ? "no se puede leer" : "la ROM de extensión tiene que medir 512 KB");
            return 2;
        }
        memcpy(mem + ROM_ESPEJO, mem, ROM_LEN);
    }
    memset(mem, 0, 2 * ROM_LEN + 1);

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
       chip_largo >> 10, slow_largo >> 10, (unsigned)(largo >> 10), rom, ext ? ", extensión " : "", ext ? ext : "",
       segundos, interprete ? "el intérprete de RelevoJIT" : "el JIT de RelevoJIT");

    caja_maquina_encender(mem, chip_largo, 0);
    /* Las capturas: la hora llega por lo menos al cuadro más alto pedido, y unos pocos más (un cuadro PAL largo son
       313 líneas de 227,5 ciclos de color: algo más de RELOJ / 50). */
    uint64_t limite = (uint64_t)segundos * RELOJ;
    for (int c = 0; c < capturas_n; c++) {
        caja_maquina_captura(capturas[c].cuadro, capturas[c].ruta);
        uint64_t h = (uint64_t)(capturas[c].cuadro + 5) * 313 * 455;
        if (h > limite) limite = h;
    }
    caja_maquina_estado(&visto);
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
    uint64_t h = hora(), us = plat_ahora_us() - t0;
    tz("fin");
    dice("maquina: %u.%03u s de hora del Amiga en %u.%03u s; %lu plazos, %lu veces en STOP (%u.%03u s saltados), "
         "%lu RESET\n",
         (unsigned)(h / RELOJ), (unsigned)(h % RELOJ * 1000 / RELOJ), (unsigned)(us / 1000000),
         (unsigned)(us % 1000000 / 1000), (unsigned long)plazos, (unsigned long)paradas, (unsigned)(salto / RELOJ),
         (unsigned)(salto % RELOJ * 1000 / RELOJ), (unsigned long)reinicios);
    if (traza) {
        dice("maquina: interrupciones por nivel: 1:%lu 2:%lu 3:%lu 4:%lu 5:%lu 6:%lu; otras excepciones: %lu\n",
             (unsigned long)interrupciones[1], (unsigned long)interrupciones[2], (unsigned long)interrupciones[3],
             (unsigned long)interrupciones[4], (unsigned long)interrupciones[5], (unsigned long)interrupciones[6],
             (unsigned long)excepciones);
        dice("maquina: accesos a nada: %lu, en %d direcciones%s\n", (unsigned long)nadie_total, nadie_n,
             nadie_sin_sitio ? " (y más sin apuntar)" : "");
        for (int i = 0; i < nadie_n; i++)
            dice("maquina:   %s $%06x%s (%s): %lu\n", nadie[i].escritura ? "escribe" : "lee    ", nadie[i].dir,
                 nadie[i].tipo == T_CUSTOM ? "" : " (la página)", nombre_tipo[nadie[i].tipo],
                 (unsigned long)nadie[i].veces);
    }
    caja_maquina_estado(&visto);
    uint32_t dmacon = caja_maquina_leer(0xDFF002, 2, h);
    dice("maquina: COLOR00-03 $%03x $%03x $%03x $%03x, BPLCON0 $%04x, DMACONR $%04x, OVL %u, LED %s, DF0 en el "
         "cilindro %u con %lu pasos\n",
         visto.color00, visto.colores[0], visto.colores[1], visto.colores[2], visto.bplcon0, dmacon, visto.ovl,
         visto.led ? "encendido" : "apagado", visto.df0_cilindro, (unsigned long)visto.df0_pasos);
    if (capturas_n) {
        dice("maquina: %lu cuadros de imagen; %u capturas guardadas de %d\n", (unsigned long)visto.cuadros,
             visto.capturas, capturas_n);
        if (visto.capturas != (uint32_t)capturas_n && !codigo_salida) codigo_salida = 5;
    }
    if (volcado && caja_maquina_guardar(volcado, mem, chip_largo))
        dice("maquina: no se pudo escribir la chip RAM en %s\n", volcado);
    serie_sacar();
    if (serie_bytes) dice("maquina: %lu bytes por el puerto serie\n", (unsigned long)serie_bytes);
    if (serie && caja_maquina_guardar(serie, serie_todo, serie_n))
        dice("maquina: no se pudo escribir lo del puerto serie en %s\n", serie);
    volcar();
    return codigo_salida;
}
