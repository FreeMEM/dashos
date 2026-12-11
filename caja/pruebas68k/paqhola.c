/*
    S48, punto 7 (lo pidió el usuario): el programa Amiga del paquete de pruebas de Paq (`paqhola`, en el repositorio que
    hace tools/repo_paq.py). Lo instala `paq install paqhola` en Packages:Amiga/PaqHola y se abre desde el lanzador, en
    la caja Amiga.

    Dice de qué cajón se abrió (PROGDIR:, con NameFromLock) y lee PROGDIR:LEEME, que va en el mismo paquete; abre una
    ventana "Hola desde Paq" con los dos textos y espera a que la cierren, como mucho 120 s. Lo que dice, con la marca
    "[caja-amiga] paqhola:", sale por la serie (la prueba lo busca ahí). Devuelve 0 si la cerraron, 5 si se cerró sola
    y 20 o más si algo falló. Los textos, en ASCII.
*/
#include <exec/types.h>
#include <exec/execbase.h>
#include <dos/dos.h>
#include <intuition/intuition.h>
#include <graphics/gfx.h>
#include <graphics/rastport.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/intuition.h>
#include <proto/graphics.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct IntuitionBase *IntuitionBase;
struct GfxBase *GfxBase;

static void decir(CONST_STRPTR f, LONG a, LONG b)
{
    LONG args[2] = { a, b };
    VPrintf(f, args);
}

static LONG largo(const char *s)
{
    LONG n = 0;
    while (s[n])
        n++;
    return n;
}

static LONG cerrar_todo(LONG r)
{
    if (GfxBase)
        CloseLibrary((struct Library *)GfxBase);
    if (IntuitionBase)
        CloseLibrary((struct Library *)IntuitionBase);
    CloseLibrary((struct Library *)DOSBase);
    return r;
}

/* La primera función del hunk de código: por aquí entra el programa (saludo_entrada.s). */
LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 36);
    if (!DOSBase)
        return 20;
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    if (!IntuitionBase || !GfxBase) {
        PutStr((CONST_STRPTR)"  [caja-amiga] paqhola: sin intuition.library o graphics.library\n");
        return cerrar_todo(21);
    }

    /* De dónde se abrió: su cajón. */
    static char cajon[128];
    cajon[0] = 0;
    BPTR dir = GetProgramDir();
    if (!dir || !NameFromLock(dir, (STRPTR)cajon, sizeof(cajon)))
        decir((CONST_STRPTR)"  [caja-amiga] paqhola: sin PROGDIR: (IoErr %ld)\n", IoErr(), 0);

    /* Lo que trae al lado, en su paquete. */
    static char texto[64];
    LONG n = -1;
    BPTR fh = Open((CONST_STRPTR)"PROGDIR:LEEME", MODE_OLDFILE);
    if (fh) {
        n = Read(fh, texto, sizeof(texto) - 1);
        Close(fh);
    }
    if (n < 0) {
        decir((CONST_STRPTR)"  [caja-amiga] paqhola: PROGDIR:LEEME no se abre (IoErr %ld)\n", IoErr(), 0);
        n = 0;
    }
    texto[n] = 0;
    while (n > 0 && (texto[n - 1] == '\n' || texto[n - 1] == '\r'))
        texto[--n] = 0;
    decir((CONST_STRPTR)"  [caja-amiga] paqhola: abierto desde %s; PROGDIR:LEEME dice \"%s\"\n", (LONG)cajon, (LONG)texto);

    struct Window *w = OpenWindowTags(NULL, WA_Left, 60, WA_Top, 60, WA_InnerWidth, 360, WA_InnerHeight, 90,
                                      WA_Title, (ULONG) "Hola desde Paq", WA_CloseGadget, TRUE, WA_DragBar, TRUE,
                                      WA_DepthGadget, TRUE, WA_Activate, TRUE, WA_IDCMP, IDCMP_CLOSEWINDOW, TAG_END);
    if (!w) {
        PutStr((CONST_STRPTR)"  [caja-amiga] paqhola: OpenWindowTags dio NULL\n");
        return cerrar_todo(22);
    }
    struct RastPort *rp = w->RPort;
    LONG x0 = w->BorderLeft, y0 = w->BorderTop;
    SetAPen(rp, 1);
    SetBPen(rp, 0);
    SetDrMd(rp, JAM2);
    static const char hola[] = "Programa Amiga instalado con Paq";
    Move(rp, x0 + 14, y0 + 16 + rp->TxBaseline);
    Text(rp, (CONST_STRPTR)hola, sizeof(hola) - 1);
    Move(rp, x0 + 14, y0 + 36 + rp->TxBaseline);
    Text(rp, (CONST_STRPTR)cajon, largo(cajon));
    SetAPen(rp, 2);
    Move(rp, x0 + 14, y0 + 56 + rp->TxBaseline);
    Text(rp, (CONST_STRPTR)texto, n);
    PutStr((CONST_STRPTR)"  [caja-amiga] paqhola: ventana abierta; espera IDCMP_CLOSEWINDOW\n");

    /* Espera: los mensajes del UserPort, cada 100 ms (Delay(5)), como mucho 120 s. */
    BOOL cerrada = FALSE;
    LONG vueltas = 0;
    while (!cerrada && vueltas < 1200) {
        struct IntuiMessage *m;
        while ((m = (struct IntuiMessage *)GetMsg(w->UserPort))) {
            if (m->Class == IDCMP_CLOSEWINDOW)
                cerrada = TRUE;
            ReplyMsg((struct Message *)m);
        }
        if (!cerrada) {
            Delay(5);
            vueltas++;
        }
    }
    PutStr(cerrada ? (CONST_STRPTR)"  [caja-amiga] paqhola: cerrada\n" : (CONST_STRPTR)"  [caja-amiga] paqhola: nadie la cerro en 120 s; se cierra sola\n");
    CloseWindow(w);
    return cerrar_todo(cerrada ? 0 : 5);
}
