/*
    M6 (docs/CHIPS_LOOP.md): los chips en la caja nativa (el modo mixto). Un programa que usa el sistema y toca el
    hardware, como un reproductor de módulos:

    1. Pide un temporizador del CIA-B con ciab.resource (AddICRVector: el A y, si está ocupado, el B), lo programa a
       10 ms escribiendo en sus registros y cuenta sus interrupciones mientras espera con Delay (el sistema en marcha):
       tienen que llegar 20 y, en un segundo de Delay, unas 100.
    2. Toca una muestra con Paula: pide el canal 0 a audio.device, pone su interrupción (SetIntVector de INTB_AUD0),
       escribe AUD0LC, AUD0LEN, AUD0PER y AUD0VOL y enciende su DMA. Cuenta los bloques (una interrupción por bloque de
       10 ms) en medio segundo de Delay.
    3. Lee el pie de la ROM: el tamaño en $FFFFEC y la versión en $F8000C (40.68 en el Kickstart del usuario).

    El mismo binario va al oráculo (FS-UAE con el Kickstart 40.68 del usuario; su salida, sin la línea de medidas, en
    caja/pruebas_linux/mixto.esperado). Cada paso dice "mixto: <qué>: bien" o "MAL" (en ASCII: la salida se compara tal
    cual); los números que dependen del tiempo van aparte, en la línea "mixto: medidas", que no se compara.

    Con el argumento "rom" escribe en la ROM ($F80000): en la caja, el Enforcer corta el programa; en un Amiga no pasa
    nada. Con "paula", solo la muestra (para grabar la salida de sonido de la caja, caja/pruebas_linux/mixto.sh).
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <exec/interrupts.h>
#include <exec/io.h>
#include <hardware/intbits.h>
#include <hardware/dmabits.h>
#include <hardware/cia.h>
#include <resources/cia.h>
#include <devices/audio.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/cia.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

#define CUSTOM16(d) (*(volatile UWORD *)(0xDFF000 + (d)))
#define CUSTOM32(d) (*(volatile ULONG *)(0xDFF000 + (d)))
#define INTENA 0x09A
#define INTREQ 0x09C
#define DMACON 0x096
#define AUD0LC 0x0A0
#define AUD0LEN 0x0A4
#define AUD0PER 0x0A6
#define AUD0VOL 0x0A8
#define CIAB(r) (*(volatile UBYTE *)(0xBFD000 + 0x100 * (r)))
enum { TALO = 4, TAHI = 5, TBLO = 6, TBHI = 7, CRA = 14, CRB = 15 };

/* 10 ms: 7094 pulsos del reloj E (709.379 Hz en PAL). */
#define LATCH 7094
#define TICS_PEDIDOS 20
/* En un segundo de Delay (50 tics de dos): 100, con margen. */
#define EN_UN_SEGUNDO_MIN 80
#define EN_UN_SEGUNDO_MAX 120
/* La muestra: 50 palabras (100 bytes) a un periodo de 355 (unos 10.000 Hz): un bloque cada 10 ms. En medio segundo,
   unos 50. */
#define PALABRAS 50
#define PERIODO 355
#define BLOQUES_MIN 35
#define BLOQUES_MAX 65

/* Las interrupciones, en ensamblador: la del CIA suma 1 en is_Data (A1); la de AUD0 borra su bit de INTREQ y suma 1.
   Las dos acaban con D0 a 0 (Z puesto). */
void cuenta_cia(void);
void cuenta_aud0(void);
__asm__(
    "\t.text\n\t.even\n"
    "\t.globl _cuenta_cia\n_cuenta_cia:\n"
    "\taddq.l #1,(a1)\n"
    "\tmoveq #0,d0\n"
    "\trts\n"
    "\t.globl _cuenta_aud0\n_cuenta_aud0:\n"
    "\tmove.w #0x0080,0xDFF09C\n"
    "\taddq.l #1,(a1)\n"
    "\tmoveq #0,d0\n"
    "\trts\n");

static void di(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

static LONG fallos;

static void mira(int bien, const char *que)
{
    if (!bien) fallos++;
    di("mixto: %s: %s\n", (LONG)que, (LONG)(bien ? "bien" : "MAL"), 0, 0);
}

static volatile ULONG tics_cia, bloques;
static LONG en_un_segundo = -1, tics_hasta = -1, en_medio_segundo = -1;

static void prueba_cia(void)
{
    struct Library *ciab = OpenResource((CONST_STRPTR) "ciab.resource");
    mira(ciab != NULL, "ciab.resource abre");
    if (!ciab) return;
    static struct Interrupt in;
    in.is_Node.ln_Type = NT_INTERRUPT;
    in.is_Node.ln_Pri = 0;
    in.is_Node.ln_Name = (char *)"mixto";
    in.is_Data = (APTR)&tics_cia;
    in.is_Code = cuenta_cia;
    WORD bit = -1;
    if (AddICRVector(ciab, CIAICRB_TA, &in) == NULL) bit = CIAICRB_TA;
    else if (AddICRVector(ciab, CIAICRB_TB, &in) == NULL) bit = CIAICRB_TB;
    mira(bit >= 0, "un temporizador del CIA-B con AddICRVector");
    if (bit < 0) return;
    int a = bit == CIAICRB_TA;
    int lo = a ? TALO : TBLO, hi = a ? TAHI : TBHI, cr = a ? CRA : CRB;
    /* Continuo, con el reloj E, carga forzada y en marcha (CRA: START, LOAD; RUNMODE a 0). En CRB, INMODE a 0. */
    CIAB(cr) = 0;
    CIAB(lo) = LATCH & 0xFF;
    CIAB(hi) = LATCH >> 8;
    AbleICR(ciab, CIAICRF_SETCLR | (1 << bit));
    CIAB(cr) = CIACRAF_LOAD | CIACRAF_START;
    /* Con el sistema en marcha, Delay (1 tic de dos, 20 ms) hasta que llegan TICS_PEDIDOS; como mucho 3 s. */
    LONG esperas = 0;
    while (tics_cia < TICS_PEDIDOS && esperas < 150) {
        Delay(1);
        esperas++;
    }
    tics_hasta = esperas;
    mira(tics_cia >= TICS_PEDIDOS, "llegan 20 interrupciones del CIA-B con el programa esperando");
    ULONG antes = tics_cia;
    Delay(50);
    en_un_segundo = (LONG)(tics_cia - antes);
    mira(en_un_segundo >= EN_UN_SEGUNDO_MIN && en_un_segundo <= EN_UN_SEGUNDO_MAX,
         "unas 100 interrupciones de 10 ms en un segundo de Delay");
    CIAB(cr) = 0;
    AbleICR(ciab, 1 << bit);
    RemICRVector(ciab, bit, &in);
    ULONG quieto = tics_cia;
    Delay(5);
    mira(tics_cia == quieto, "parado y quitado, no llega ninguna mas");
}

static void prueba_paula(void)
{
    struct MsgPort *p = CreateMsgPort();
    struct IOAudio *io = p ? (struct IOAudio *)CreateIORequest(p, sizeof(struct IOAudio)) : NULL;
    UBYTE *m = AllocMem(2 * PALABRAS, MEMF_CHIP);
    if (!io || !m) {
        mira(0, "memoria para la muestra");
        return;
    }
    /* Una onda cuadrada: media muestra arriba y media abajo. */
    for (int i = 0; i < 2 * PALABRAS; i++) m[i] = i < PALABRAS ? 0x60 : 0xA0;
    static UBYTE canales[] = { 1 };
    io->ioa_Request.io_Message.mn_Node.ln_Pri = ADALLOC_MAXPREC;
    io->ioa_Data = canales;
    io->ioa_Length = sizeof canales;
    int abierto = OpenDevice((CONST_STRPTR) "audio.device", 0, (struct IORequest *)io, 0) == 0;
    mira(abierto, "audio.device da el canal 0");
    if (abierto) {
        static struct Interrupt in;
        in.is_Node.ln_Type = NT_INTERRUPT;
        in.is_Node.ln_Name = (char *)"mixto aud0";
        in.is_Data = (APTR)&bloques;
        in.is_Code = cuenta_aud0;
        struct Interrupt *viejo = SetIntVector(INTB_AUD0, &in);
        CUSTOM16(INTREQ) = INTF_AUD0;
        CUSTOM32(AUD0LC) = (ULONG)m;
        CUSTOM16(AUD0LEN) = PALABRAS;
        CUSTOM16(AUD0PER) = PERIODO;
        CUSTOM16(AUD0VOL) = 64;
        CUSTOM16(INTENA) = INTF_SETCLR | INTF_AUD0;
        CUSTOM16(DMACON) = DMAF_SETCLR | DMAF_MASTER | DMAF_AUD0;
        Delay(2);
        ULONG antes = bloques;
        Delay(25);
        en_medio_segundo = (LONG)(bloques - antes);
        CUSTOM16(DMACON) = DMAF_AUD0;
        CUSTOM16(INTENA) = INTF_AUD0;
        CUSTOM16(INTREQ) = INTF_AUD0;
        CUSTOM16(AUD0VOL) = 0;
        SetIntVector(INTB_AUD0, viejo);
        mira(en_medio_segundo >= BLOQUES_MIN && en_medio_segundo <= BLOQUES_MAX,
             "Paula toca la muestra: unos 50 bloques de 10 ms en medio segundo (SetIntVector de AUD0)");
        CloseDevice((struct IORequest *)io);
    }
    FreeMem(m, 2 * PALABRAS);
    DeleteIORequest((struct IORequest *)io);
    DeleteMsgPort(p);
}

static void prueba_rom(void)
{
    ULONG largo = *(volatile ULONG *)0xFFFFEC;
    ULONG version = *(volatile ULONG *)0xF8000C;
    di("mixto: la ROM: $%08lx en $FFFFEC, $%08lx en $F8000C\n", (LONG)largo, (LONG)version, 0, 0);
    mira(largo == 0x00080000, "el tamano de la ROM en $FFFFEC es 512 KB");
    mira(version == ((40UL << 16) | 68), "la version en $F8000C es 40.68");
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR) "dos.library", 37);
    if (!DOSBase) return 20;
    UBYTE *arg = (UBYTE *)GetArgStr();
    if (arg && arg[0] == 'r' && arg[1] == 'o' && arg[2] == 'm') {
        PutStr((CONST_STRPTR) "mixto: escribe en la ROM\n");
        *(volatile UWORD *)0xF80000 = 0;
        PutStr((CONST_STRPTR) "mixto: sigue tras escribir en la ROM\n");
        return 0;
    }
    if (arg && arg[0] == 'p' && arg[1] == 'a' && arg[2] == 'u') {
        prueba_paula();
        di("mixto: %ld fallos\n", fallos, 0, 0, 0);
        return fallos ? 10 : 0;
    }
    prueba_cia();
    prueba_paula();
    prueba_rom();
    di("mixto: medidas: %ld esperas de 20 ms hasta 20 tics, %ld tics en 1 s, %ld bloques en 0,5 s\n", tics_hasta,
       en_un_segundo, en_medio_segundo, 0);
    di("mixto: %ld fallos\n", fallos, 0, 0, 0);
    CloseLibrary((struct Library *)DOSBase);
    return fallos ? 10 : 0;
}
