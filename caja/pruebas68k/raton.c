/*
    M6c (docs/CHIPS_LOOP.md): los botones del ratón en los chips del modo mixto, como los lee ProTracker 4.1. Abre una
    ventana y, sin esperar nunca (da vueltas con SetSignal, como ProTracker), lee el botón izquierdo en el CIA-A
    ($BFE001, bit 6, 0 = pulsado) y el derecho y el central en POTGOR ($DFF016, bits 10 y 8) durante unos segundos
    (mixto.sh le da un clic con el compositor de mentira). Dice si vio el izquierdo pulsado y luego suelto, y que el
    derecho y el central no se pulsaron. Sin clic, ninguno pulsado.
    Sin oráculo: en FS-UAE no hay quien haga el clic; lo esperado va escrito a mano en mixto.sh.
*/
#include <exec/types.h>
#include <intuition/intuition.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct IntuitionBase *IntuitionBase;

static void escribe(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

#define CIAA_PRA (*(volatile UBYTE *)0xBFE001)
#define POTGOR (*(volatile UWORD *)0xDFF016)

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !IntuitionBase)
        return 20;
    struct Window *w = OpenWindowTags(NULL, WA_Left, 40, WA_Top, 40, WA_InnerWidth, 200, WA_InnerHeight, 100,
                                      WA_Title, (ULONG) "raton", WA_Activate, TRUE, WA_RMBTrap, TRUE, TAG_DONE);
    if (!w) {
        PutStr((CONST_STRPTR)"raton: sin ventana\n");
        return 21;
    }
    // Unos 6 s por el reloj del sistema (DateStamp), sin esperar.
    struct DateStamp d0, d;
    DateStamp(&d0);
    LONG lecturas = 0, izq_pulsado = 0, izq_suelto_despues = 0, der = 0, cen = 0;
    for (;;) {
        SetSignal(0, 0);
        DateStamp(&d);
        LONG tics = (d.ds_Minute - d0.ds_Minute) * 60 * 50 + (d.ds_Tick - d0.ds_Tick);
        if (tics > 6 * 50)
            break;
        UBYTE a = CIAA_PRA;
        UWORD p = POTGOR;
        lecturas++;
        if (!(a & 0x40))
            izq_pulsado++;
        else if (izq_pulsado)
            izq_suelto_despues = 1;
        if (!(p & (1 << 10)))
            der++;
        if (!(p & (1 << 8)))
            cen++;
    }
    CloseWindow(w);
    escribe("raton: lecturas %s\n", (LONG)(lecturas > 1000 ? "muchas" : "pocas"), 0, 0, 0);
    escribe("raton: izquierdo pulsado %s, suelto despues %s\n", (LONG)(izq_pulsado ? "si" : "no"),
            (LONG)(izq_suelto_despues ? "si" : "no"), 0, 0);
    escribe("raton: derecho pulsado %s, central pulsado %s\n", (LONG)(der ? "si" : "no"), (LONG)(cen ? "si" : "no"), 0,
            0);
    return 0;
}
