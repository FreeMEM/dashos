/*
    DashOS, M1-M4 (docs/CHIPS_LOOP.md, fase 2): lo de la máquina entera que no depende del motor (maquina.h). Lo
    incluyen maquina.c (x86, RelevoJIT) y maquina_emu68.c (ARM, Emu68), que dan antes de incluirlo:

        static uint64_t hora(void);                 la hora de la máquina, en ciclos de 68000
        static uint32_t pc_ahora(void);             el PC del 68k (para la traza)
        static void motor_pagina(uint32_t p, enum tipo t);   la página de 64 KB número p pasa a ser de ese tipo
        static void motor_ovl(int ovl);             OVL cambió (tras motor_pagina de los primeros 512 KB)
        static void motor_nivel(unsigned ipl);      el nivel que piden los chips cambió
        static void motor_plazo(void);              el plazo de los chips cambió (en `plazo`)
        static void tras_chips(uint64_t h, int escritura, uint32_t valor, unsigned largo);  tras un acceso a los chips
        static void motor_dma(uint32_t desde, uint32_t largo);  N1: el DMA del disco escribió ahí en la chip RAM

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

    Toda la memoria del Amiga (los 16 MB de los 24 bits del 68000) está en `mem`, en el orden del 68k: la chip RAM
    desde 0, la slow RAM en $C00000, la ROM en $F80000 y su espejo (o la extensión) en $E00000. Cada motor la deja ver
    al 68k a su manera.

    M3: la ROM de AROS. Son dos ficheros de 512 KB, la principal ($F80000) y la de extensión ($E00000): --ext da la
    segunda, como kickstart_ext_file en FS-UAE (el oráculo toma así los mismos dos ficheros). También vale un fichero
    de 1 MB con las dos juntas, la extensión primero (la forma en que se juntan para quien carga una sola ROM).
    Sin ROM, --maquina toma la de AROS de la caché de tools/rom_aros.sh ($DASHOS_ROM_AROS o ~/.cache/dashos-rom-aros:
    aros-rom.bin y aros-ext.bin). La extensión es memoria de solo lectura en $E00000-$E7FFFF; en el A500 ahí se ve la
    ROM otra vez (vAmiga, Memory.cpp), y una placa con la ROM de extensión la tapa (como el CDTV o el A1000 con su
    WCS: el manual no lo cuenta).
    El puerto serie (caja/chips, uart.rs): AROS escribe su registro por ahí. Con CAJA_AMIGA_TRAZA=serie sale por la
    traza, línea a línea; con --serie fichero, en un fichero al acabar.

    N1 (fase 3): --df0 fichero.adf mete un disco en DF0 (un ADF de un disco DD, 901 120 bytes; solo lectura: el disco
    va protegido contra escritura). El fichero se lee en la zona sin nada de `mem` ($200000-$9FFFFF, que el 68k no ve
    como memoria), se copia a los chips (caja/chips: disquetera.rs, mfm.rs y disco.rs) y se borra. Lo que escribe el
    DMA del disco en la chip RAM se le dice al motor (motor_dma), por si es código. Con CAJA_AMIGA_TRAZA=df0 (o
    maquina), cada DMA del disco acabado.

    Fichero propio de DashOS (MPL-2.0).
*/

#include <stdint.h>
#include <stdarg.h>
#include "caja.h"
#include "maquina.h"
#include "motor.h"
#include "plataforma.h"
#if defined(__aarch64__)
/* El support.h de Emu68 trae RegLock.h, que no va con -mgeneral-regs-only (maquina_emu68.c): lo que se usa de él. */
void vkprintf_pc(void (*putc_f)(void *data, char c), void *putc_data, const char *format, va_list args);
void *memcpy(void *dst, const void *src, size_t sz);
void *memset(void *ptr, int fill, size_t sz);
#else
#include "support.h"
#endif


/* --- Los chips de la máquina (pegamento/src/maquina.rs) --- */

struct estado_maquina {
    uint64_t nadie, df0_pasos;
    uint32_t ultimo_nadie, ovl, color00, led, df0_cilindro, df0_motor;
    uint32_t colores[3], bplcon0;
    uint64_t cuadros;
    uint32_t capturas, capturas_fallidas;
    uint64_t huella;
    uint32_t captura_larga;
    uint32_t df0_disco;
    uint64_t df0_bloques, df0_palabras, df0_vueltas;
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
int caja_maquina_df0(const uint8_t *adf, size_t largo);
int caja_maquina_dma(uint32_t *desde, uint32_t *largo);
/* M5: la ventana del compositor (pegamento/src/maquina_ventana.rs). */
struct estado_ventana {
    uint64_t presentados, saltados, dormido_us, huella_pares, huella_impares;
    uint32_t abierta, con_barra, entrelazada, ancho, alto, x_imagen;
};
int caja_maquina_ventana(uint32_t llave);
void caja_maquina_ventana_estado(struct estado_ventana *e);
int caja_maquina_ventana_final(void);
void caja_maquina_ventana_esperar(void);

/* --- El mapa --- */

#define MEM_LEN    0x01000000u
#define PAGINA     0x00010000u             /* 64 KB */
#define PAGINAS    (MEM_LEN / PAGINA)
#define ROM        0x00F80000u
#define ROM_LEN    0x00080000u
#define ROM_ESPEJO 0x00E00000u
#define SLOW       0x00C00000u
#define RELOJ      7093790u                /* ciclos de 68000 por segundo, PAL */

enum tipo {
    T_NADA = 0,
    T_RAM,          /* chip RAM o slow RAM, directa */
    T_ROM,          /* directa, de solo lectura */
    T_CHIP_ESPEJO,  /* la chip RAM otra vez */
    T_OVL,          /* la ROM tapando la chip RAM */
    T_PAGINA0,      /* la primera página de la chip RAM, del anfitrión para ver los vectores (traza, x86) */
    T_CIA,
    T_CUSTOM,
    T_RELOJ,
    T_AUTOCONF,
};
static const char *const nombre_tipo[] = { "nada", "RAM", "ROM", "chip RAM (espejo)", "ROM sobre la chip RAM",
                                           "página 0", "CIA", "chips", "reloj (no hay)", "autoconfiguración" };

static uint8_t *mem;
static uint8_t tipo[PAGINAS];
static uint32_t chip_largo = 512u << 10, slow_largo;
static int traza, traza_blit, traza_custom, traza_serie, traza_df0;

/* M3: lo que sale por el puerto serie: para la traza, la línea en curso; para --serie, todo (hasta SERIE_MAX). */
#define SERIE_MAX (1u << 20)
static char serie_linea[160];
static unsigned serie_largo_linea;
static uint8_t serie_todo[SERIE_MAX];
static size_t serie_n;
static uint64_t serie_bytes;

/* El tiempo y las interrupciones. */
static uint64_t salto;                      /* lo saltado con la CPU en STOP */
static uint64_t plazo = UINT64_MAX;
static unsigned ipl;
static uint64_t plazos, paradas, reinicios, interrupciones[8], excepciones;

static uint64_t hora(void);
static uint32_t pc_ahora(void);
static void motor_pagina(uint32_t p, enum tipo t);
static void motor_ovl(int ovl);
static void motor_nivel(unsigned ipl);
static void motor_plazo(void);
static void tras_chips(uint64_t h, int escritura, uint32_t valor, unsigned largo);
static void motor_dma(uint32_t desde, uint32_t largo);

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
static void vtz(const char *f, va_list v)
{
    uint64_t h = hora();
    dice("maquina: [%4u.%06u s, %10lu] PC $%06x ", (unsigned)(h / RELOJ), (unsigned)(h % RELOJ * 1000000 / RELOJ),
         (unsigned long)h, pc_ahora() & 0xFFFFFF);
    vkprintf_pc(tpon, 0, f, v);
    tpon(0, '\n');
}

static void tz(const char *f, ...)
{
    if (!traza) return;
    va_list v;
    va_start(v, f);
    vtz(f, v);
    va_end(v);
}

/* M4b: las líneas de la traza que se piden sueltas (CAJA_AMIGA_TRAZA=serie o df0, sin "maquina"): solo esas. */
static void tz_suelta(int pedida, const char *f, ...)
{
    if (!traza && !pedida) return;
    va_list v;
    va_start(v, f);
    vtz(f, v);
    va_end(v);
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
    uint32_t clave = t == T_CUSTOM ? dir : dir & ~(PAGINA - 1);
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
    for (uint32_t p = desde / PAGINA; p < hasta / PAGINA; p++) {
        tipo[p] = (uint8_t)t;
        motor_pagina(p, t);
    }
}

/* OVL: los primeros 512 KB, la ROM o la chip RAM (con la traza, en x86, la primera página del anfitrión). */
static int ovl_puesto = -1;

static void mapear_ovl(int ovl)
{
    if (ovl == ovl_puesto) return;
    ovl_puesto = ovl;
    if (ovl) poner(0, ROM_LEN, T_OVL);
    else poner(0, ROM_LEN, T_RAM);
    motor_ovl(ovl);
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

/* M4b: la espera del disco (--espera-disco): los pasos de DF0 desde los ESPERA_DESDE s de hora del Amiga. Tras el
   arranque, el Kickstart 3.1 y AROS buscan el disco moviendo el cabezal cada 2,5 s más o menos (la primera vez, antes
   de los 3 s). */
#define ESPERA_DESDE 4
static uint64_t df0_tarde;

/* M4b: las capturas, para comparar las de la pantalla entrelazada con --pares. (Más abajo, con los argumentos.) */
static int captura_sin_fichero(uint64_t cuadro);
static void huella_vista(uint64_t cuadro, uint64_t huella, int campo);

static void rearmar(uint64_t h)
{
    struct caja_plazo p = caja_maquina_plazo(h);
    plazo = p.siguiente;
    /* N1: lo que haya escrito el DMA del disco, al motor (puede ser código que se acaba de cargar). */
    uint32_t dma_desde, dma_largo;
    if (caja_maquina_dma(&dma_desde, &dma_largo)) motor_dma(dma_desde, dma_largo);
    if (p.ipl != ipl) {
        ipl = p.ipl;
        motor_nivel(ipl);
    }
    motor_plazo();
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
            tz_suelta(1, "serie: %s", serie_linea);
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
    /* M2: cada captura, con su huella, siempre (la prueba la mira). M4b: las de --huellas no van a un fichero. */
    if (e.capturas != visto.capturas) {
        dice("maquina: cuadro %lu %s, huella %016lx\n", (unsigned long)e.cuadros,
             captura_sin_fichero(e.cuadros) ? "visto" : "guardado", (unsigned long)e.huella);
        /* M3: con entrelazado (BPLCON0, LACE), qué campo es: el del cuadro largo (313 líneas) o el del corto. */
        if (e.bplcon0 & 4)
            dice("maquina: cuadro %lu: campo %s (entrelazado)\n", (unsigned long)e.cuadros,
                 e.captura_larga ? "largo" : "corto");
        huella_vista(e.cuadros, e.huella, e.bplcon0 & 4 ? (e.captura_larga ? 1 : 2) : 0);
    }
    if (e.capturas_fallidas != visto.capturas_fallidas)
        dice("maquina: cuadro %lu: no se pudo guardar la captura\n", (unsigned long)e.cuadros);
    if (traza) {
        if (e.color00 != visto.color00) tz("COLOR00 $%03x", e.color00);
        if (e.nadie > visto.nadie) a_nadie(e.ultimo_nadie, escritura, T_CUSTOM, valor, largo);
        if (e.led != visto.led) tz("LED %s", e.led ? "encendido" : "apagado");
    }
    if (e.df0_motor != visto.df0_motor) tz_suelta(traza_df0, "DF0: motor %s", e.df0_motor ? "en marcha" : "parado");
    if (e.df0_bloques != visto.df0_bloques && e.df0_bloques)
        tz_suelta(traza_df0, "DF0: DMA del disco acabado (%lu en total, %lu palabras), cilindro %u",
                  (unsigned long)e.df0_bloques, (unsigned long)e.df0_palabras, e.df0_cilindro);
    if (e.df0_pasos != visto.df0_pasos) {
        tz_suelta(traza_df0, "DF0: paso, cilindro %u", e.df0_cilindro);
        if (hora() >= (uint64_t)ESPERA_DESDE * RELOJ) df0_tarde += e.df0_pasos - visto.df0_pasos;
    }
    visto = e;
}

static uint32_t maquina_chips_leer(uint32_t dir, unsigned largo)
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

static void maquina_chips_escribir(uint32_t dir, uint32_t v, unsigned largo)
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

static void vector_leido(uint32_t dir);   /* x86: la traza de las excepciones (maquina.c) */

/* Un acceso del 68k a la memoria del Amiga que el motor no hace directamente: `largo` bytes (1, 2 o 4) en `dir` (24
   bits), en el orden del 68k. */
static uint32_t leer(void *ctx, uint32_t dir, unsigned largo)
{
    (void)ctx;
    dir &= MEM_LEN - 1;
    enum tipo t = (enum tipo)tipo[dir / PAGINA];
    switch (t) {
    case T_RAM:
    case T_ROM: return leer_mem(dir, largo);
    case T_OVL: return leer_mem(ROM + (dir & (ROM_LEN - 1)), largo);
    case T_CHIP_ESPEJO: return leer_mem(dir & (chip_largo - 1), largo);
    case T_PAGINA0:
        if (largo == 4 && dir >= 8 && dir < 0x100 && !(dir & 3)) vector_leido(dir);
        return leer_mem(dir, largo);
    case T_CIA: return maquina_chips_leer(dir_cia(dir), largo);
    case T_CUSTOM: return maquina_chips_leer(dir_custom(dir), largo);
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
    enum tipo t = (enum tipo)tipo[dir / PAGINA];
    switch (t) {
    case T_RAM: escribir_mem(dir, v, largo); return;
    case T_ROM: return;   /* de solo lectura: lo escrito se pierde */
    case T_CHIP_ESPEJO: escribir_mem(dir & (chip_largo - 1), v, largo); return;
    case T_PAGINA0: escribir_mem(dir, v, largo); return;
    case T_CIA: maquina_chips_escribir(dir_cia(dir), v, largo); return;
    case T_CUSTOM: maquina_chips_escribir(dir_custom(dir), v, largo); return;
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

/* --- Los argumentos, la ROM y el final --- */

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
    dice("                [--volcado fichero] [--serie fichero] [--huellas N1,N2,...] [--pares L:C...] [--espera-disco]\n");
    dice("                [--ventana] [--df0 fichero.adf]\n");
    dice("  arranca la ROM (un Kickstart de 256 o 512 KB) en un A500 sin ampliaciones; DF0 sin disco\n");
    dice("  --df0: un disco en DF0 (un ADF de 880 KB), protegido contra escritura\n");
    dice("  --ext: la ROM de extensión (512 KB, en $E00000), como la de AROS; o una ROM de 1 MB con las dos\n");
    dice("  sin ROM: la de AROS, de la caché de tools/rom_aros.sh ($DASHOS_ROM_AROS o ~/.cache/dashos-rom-aros)\n");
    dice("  --interprete: el intérprete de RelevoJIT (solo en x86)\n");
    dice("  --serie: lo que sale por el puerto serie, al acabar, en un fichero\n");
    dice("  --captura: la imagen de Denise (752 x 286) del cuadro N (1 es el primero) como PNG\n");
    dice("  --capturas: los cuadros N1, N2... en <prefijo>N1.png, <prefijo>N2.png...\n");
    dice("  --volcado: la chip RAM al acabar, tal cual (para mirar; lo que hay la ha escrito la ROM: fuera de git)\n");
    dice("  --huellas: la huella de los cuadros N1, N2..., sin guardarlos\n");
    dice("  --pares: las huellas esperadas de una pantalla entrelazada (campo largo:campo corto, en hexadecimal)\n");
    dice("  --espera-disco: al acabar, si llegó sin caer, con DF0 sondeada desde los 4 s (y los --pares)\n");
    dice("  --ventana: la imagen en una ventana del compositor (752 x 572), a la hora del Amiga; al acabar se queda\n");
    dice("             abierta con el último cuadro hasta que se cierre (en DashOS, si tiene el canal \"ventanas\")\n");
    dice("  CAJA_AMIGA_TRAZA=maquina: COLOR00, RESET, accesos a nada, excepciones y DF0, con la hora\n");
    dice("  CAJA_AMIGA_TRAZA=blit / custom: además, cada blit / cada escritura del 68k en los chips\n");
    dice("  CAJA_AMIGA_TRAZA=serie / df0: lo que sale por el puerto serie, línea a línea / lo que hace DF0\n");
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

/* "N1,N2,..." con el prefijo: <prefijo>N.png por cada uno. M4b: sin prefijo (--huellas), sin fichero: solo la huella. */
static int pedir_capturas(const char *lista, const char *prefijo)
{
    while (*lista) {
        if (capturas_n == CAPTURAS_MAX) return 0;
        char *r = rutas[capturas_n];
        int k = 0;
        if (!prefijo) {
            uint32_t n = 0;
            const char *a = lista;
            while (*lista >= '0' && *lista <= '9' && lista - a < 9) n = n * 10 + (uint32_t)(*lista++ - '0');
            if (lista == a || (*lista && *lista != ',')) return 0;
            if (*lista) lista++;
            r[0] = 0;
            if (!pedir_captura(n, r)) return 0;
            continue;
        }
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

static int captura_sin_fichero(uint64_t cuadro)
{
    for (int c = 0; c < capturas_n; c++)
        if (capturas[c].cuadro == cuadro) return !capturas[c].ruta[0];
    return 0;
}

/* M4b: --pares "L1:C1 L2:C2 ...": las huellas de una pantalla entrelazada que se esperan, de dos en dos (la del campo
   largo y la del corto; las de maquina.sh, sacadas de FS-UAE). Con ellas, cada dos capturas de cuadros seguidos (N y
   N + 1), una de cada campo, son un par; al acabar se dice cuántos pares son de los esperados. */
#define PARES_MAX 8
static uint64_t pares[PARES_MAX][2];
static int pares_n;
static struct { uint64_t cuadro, huella; int campo; } vistas[CAPTURAS_MAX];
static int vistas_n;

static void huella_vista(uint64_t cuadro, uint64_t huella, int campo)
{
    if (vistas_n == CAPTURAS_MAX) return;
    vistas[vistas_n].cuadro = cuadro;
    vistas[vistas_n].huella = huella;
    vistas[vistas_n].campo = campo;
    vistas_n++;
}

static int hex(const char **s, uint64_t *v)
{
    uint64_t n = 0;
    int k = 0;
    for (;; (*s)++, k++) {
        char c = **s;
        unsigned d = c >= '0' && c <= '9' ? (unsigned)(c - '0') : c >= 'a' && c <= 'f' ? (unsigned)(c - 'a' + 10) : 16;
        if (d == 16) break;
        n = n << 4 | d;
    }
    *v = n;
    return k > 0 && k <= 16;
}

static int leer_pares(const char *s)
{
    while (*s) {
        if (*s == ' ') { s++; continue; }
        if (pares_n == PARES_MAX || !hex(&s, &pares[pares_n][0]) || *s++ != ':' || !hex(&s, &pares[pares_n][1]))
            return 0;
        pares_n++;
    }
    return pares_n > 0;
}

/* Cuántos pares de capturas seguidas hay (`total`) y cuántos son de los esperados. */
static unsigned pares_iguales(unsigned *total)
{
    unsigned t = 0, iguales = 0;
    for (int i = 0; i + 1 < vistas_n; i++) {
        if (vistas[i + 1].cuadro != vistas[i].cuadro + 1) continue;
        t++;
        int a = vistas[i].campo, b = vistas[i + 1].campo;
        uint64_t largo = a == 1 ? vistas[i].huella : vistas[i + 1].huella;
        uint64_t corto = a == 1 ? vistas[i + 1].huella : vistas[i].huella;
        if (a && b && a != b)
            for (int p = 0; p < pares_n; p++)
                if (pares[p][0] == largo && pares[p][1] == corto) { iguales++; break; }
        i++;
    }
    *total = t;
    return iguales;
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

/* Lo pedido en la línea de órdenes. */
static const char *rom, *ext, *volcado, *serie, *df0;
static int de_la_cache, interprete, espera_disco, ventana;
static uint32_t segundos = 10;
static long rom_largo;

/* Los argumentos (argv[0] es "--maquina"): 0 si valen, o el código de salida. */
static int argumentos(int argc, char **argv)
{
    uint32_t kb;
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
        } else if (igual(argv[i], "--huellas") && i + 1 < argc && pedir_capturas(argv[i + 1], 0)) {
            i++;
        } else if (igual(argv[i], "--pares") && i + 1 < argc && leer_pares(argv[i + 1])) {
            i++;
        } else if (igual(argv[i], "--espera-disco")) {
            espera_disco = 1;
        } else if (igual(argv[i], "--ventana")) {
            ventana = 1;
        } else if (igual(argv[i], "--volcado") && i + 1 < argc) {
            volcado = argv[++i];
        } else if (igual(argv[i], "--ext") && i + 1 < argc) {
            ext = argv[++i];
        } else if (igual(argv[i], "--serie") && i + 1 < argc) {
            serie = argv[++i];
        } else if (igual(argv[i], "--df0") && i + 1 < argc) {
            df0 = argv[++i];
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
    traza_df0 = contiene(plat_entorno("CAJA_AMIGA_TRAZA"), "df0");
    if (traza_blit || traza_custom) traza = 1;
#if !defined(CAJA_LINUX)
    /* M5: en DashOS, la ventana va si `inicio` le dio el canal "ventanas" (sin él, como en M4b: sin ventana). */
    if (plat_llave("ventanas") > 0) ventana = 1;
#endif
    return 0;
}

/* La ROM (y la extensión) a su sitio en `mem`: 0, o el código de salida. Se lee en la chip RAM (cabe un byte más, para
   ver si es más larga) y se lleva a su sitio. Una de 1 MB son las dos: la extensión ($E00000) y la principal
   ($F80000). */
#if !defined(CAJA_LINUX)
/* M7: la ROM elegida en Ajustes (pegamento/src/maquina_rom.rs): su largo, ya en `destino`, o 0 si va la de AROS. */
long caja_maquina_rom_ajuste(uint8_t *destino, size_t max, char *camino, size_t max_camino, char *mensaje,
                             size_t max_mensaje);
#endif

static int cargar_rom(void)
{
    long largo = -1;
#if !defined(CAJA_LINUX)
    /* M7: en DashOS, antes de la ROM de la imagen (la llave "rom-amiga", de AROS), la que se eligió en Ajustes
       (ENVARC:Amiga/maquina). Sin ella, o si ya no está o no mide lo que una ROM, la de la imagen, y se dice. Con
       ella, lo que se mira al acabar (la espera del disco y los pares de campos de FS-UAE) es de AROS: no vale. */
    static char camino[256], mensaje[384];
    if (rom[0] == 'l' && rom[1] == 'l' && rom[2] == 'a' && rom[3] == 'v' && rom[4] == 'e' && rom[5] == ':') {
        long n = caja_maquina_rom_ajuste(mem, 2 * ROM_LEN + 1, camino, sizeof camino, mensaje, sizeof mensaje);
        dice("maquina: ROM: %s\n", mensaje);
        if (n > 0) {
            largo = n;
            rom = camino;
            ext = 0;
            if (pares_n || espera_disco)
                dice("maquina: ROM: la espera del disco y la pantalla de FS-UAE son de la de AROS: no se miran\n");
            pares_n = 0;
            espera_disco = 0;
        }
    }
    if (largo < 0)
#endif
    largo = plat_fichero_leer(rom, mem, 2 * ROM_LEN + 1);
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
    rom_largo = largo;
    return 0;
}

/* Enciende los chips y pide las capturas: la hora a la que acaba la corrida. Las capturas: la hora llega por lo menos
   al cuadro más alto pedido, y unos pocos más (un cuadro PAL largo son 313 líneas de 227,5 ciclos de color: algo más
   de RELOJ / 50). */
/* N1: el ADF de --df0, a DF0. Se lee en la zona sin nada de `mem` (el 68k no la ve como memoria) y se borra. */
#define ADF_LARGO 901120u
#define ADF_SITIO 0x00200000u

static int meter_df0(void)
{
    if (!df0) return 0;
    long l = plat_fichero_leer(df0, mem + ADF_SITIO, ADF_LARGO + 1);
    int r = l == (long)ADF_LARGO ? caja_maquina_df0(mem + ADF_SITIO, ADF_LARGO) : -1;
    memset(mem + ADF_SITIO, 0, ADF_LARGO + 1);
    if (r) {
        dice("caja-amiga: %s: %s\n", df0, l < 0 ? "no se puede leer" : "un ADF tiene que medir 901120 bytes (880 KB)");
        return 2;
    }
    di("DF0: %s (protegido contra escritura)\n", df0);
    return 0;
}

static uint64_t encender(void)
{
    caja_maquina_encender(mem, chip_largo, 0);
    uint64_t limite = (uint64_t)segundos * RELOJ;
    for (int c = 0; c < capturas_n; c++) {
        caja_maquina_captura(capturas[c].cuadro, capturas[c].ruta);
        uint64_t h = (uint64_t)(capturas[c].cuadro + 5) * 313 * 455;
        if (h > limite) limite = h;
    }
    caja_maquina_estado(&visto);
    if (ventana) {
#if defined(CAJA_LINUX)
        long llave = 0;
#else
        long llave = plat_llave("ventanas");
#endif
        struct estado_ventana e;
        if (caja_maquina_ventana(llave > 0 ? (uint32_t)llave : 0)) {
            ventana = 0;
            dice("maquina: ventana: no se pudo abrir (sin compositor, o le falta algo): sigue sin ella\n");
        } else {
            caja_maquina_ventana_estado(&e);
            dice("maquina: ventana: abierta, \"Amiga\", de %ux%u (la imagen, de 752x572, en x = %u)%s\n", e.ancho,
                 e.alto, e.x_imagen, e.con_barra ? ", con la barra de DashOS" : "");
        }
    }
    return limite;
}

/* M5: tras el resumen, la ventana: lo último en pantalla, sus huellas (con --pares, si son de FS-UAE) y abierta hasta
   que se cierre. Devuelve el código de salida. */
static int ventana_acabar(int codigo_salida)
{
    if (!ventana) return codigo_salida;
    int vista = caja_maquina_ventana_final() == 0;
    struct estado_ventana e;
    caja_maquina_ventana_estado(&e);
    dice("maquina: ventana: %lu cuadros a la ventana, %lu sin búfer libre, %lu.%03lu s dormidos para ir a la hora del "
         "Amiga\n", (unsigned long)e.presentados, (unsigned long)e.saltados, (unsigned long)(e.dormido_us / 1000000),
         (unsigned long)(e.dormido_us % 1000000 / 1000));
    if (!vista) {
        dice("maquina: ventana: %s\n", e.abierta == 2 ? "la cerró el usuario" : "el último cuadro no llegó al compositor");
        return codigo_salida;
    }
    if (e.entrelazada)
        dice("maquina: ventana: en pantalla, los campos %016lx (largo, filas pares) y %016lx (corto, filas impares)\n",
             (unsigned long)e.huella_pares, (unsigned long)e.huella_impares);
    else
        dice("maquina: ventana: en pantalla, el cuadro %016lx con las líneas dobladas\n", (unsigned long)e.huella_pares);
    if (pares_n) {
        int de = 0;
        for (int p = 0; p < pares_n; p++)
            if (pares[p][0] == e.huella_pares && pares[p][1] == e.huella_impares) de = 1;
        dice("maquina: ventana: la pantalla de FS-UAE, tejida: %s\n", e.entrelazada && de ? "bien" : "MAL");
        if (!(e.entrelazada && de) && !codigo_salida) codigo_salida = 7;
    }
    dice("maquina: ventana: abierta con el último cuadro hasta que se cierre\n");
    caja_maquina_ventana_esperar();
    caja_maquina_ventana_estado(&e);
    dice("maquina: ventana: %s\n", e.abierta == 2 ? "cerrada" : "sin compositor");
    return codigo_salida;
}

/* Lo que se dice al acabar (con la hora real de la corrida, `us`); devuelve el código de salida. */
static int resumen(int codigo_salida, uint64_t us)
{
    uint64_t h = hora();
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
    if (visto.df0_disco)
        dice("maquina: DF0 con disco: %lu DMA del disco acabados, %lu palabras leídas, %lu vueltas\n",
             (unsigned long)visto.df0_bloques, (unsigned long)visto.df0_palabras, (unsigned long)visto.df0_vueltas);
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
    /* M4b: --espera-disco: los segundos pedidos sin caer, y DF0 sondeada por lo menos dos veces desde los ESPERA_DESDE
       s; con --pares, además, un tercio de los pares de campos (y por lo menos uno) con las huellas esperadas. */
    if (espera_disco) {
        unsigned total = 0, iguales = pares_n ? pares_iguales(&total) : 0;
        int bien = codigo_salida == 0 && h >= (uint64_t)segundos * RELOJ && df0_tarde >= 2 &&
                   (!pares_n || (iguales && 3 * iguales >= total));
        if (pares_n)
            dice("maquina: la espera del disco: %u s de hora del Amiga sin caer, DF0 sondeada %lu veces desde los %u s, "
                 "la pantalla en %u de %u pares de campos: %s\n",
                 segundos, (unsigned long)df0_tarde, ESPERA_DESDE, iguales, total, bien ? "bien" : "MAL");
        else
            dice("maquina: la espera del disco: %u s de hora del Amiga sin caer, DF0 sondeada %lu veces desde los %u s: "
                 "%s\n", segundos, (unsigned long)df0_tarde, ESPERA_DESDE, bien ? "bien" : "MAL");
        if (!bien && !codigo_salida) codigo_salida = 6;
    }
    return codigo_salida;
}
