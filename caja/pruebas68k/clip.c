/*
    La caja Amiga: ClipBlit de una ventana sobre sí misma con minitérminos que borran ($0A: los 4 bits de arriba a 0,
    como hace HippoPlayer; $00) y con el de copiar ($C0). Es una prueba del oráculo: la misma salida en la caja y en un
    Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Borrar es la pluma 0 (no un color negro).
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <graphics/gfx.h>
#include <intuition/intuition.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/graphics.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct GfxBase *GfxBase;
struct IntuitionBase *IntuitionBase;

#define AN 20
#define AL 6

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !GfxBase || !IntuitionBase)
        return 20;
    struct Window *w = OpenWindowTags(NULL, WA_Left, 40, WA_Top, 40, WA_Width, AN, WA_Height, AL, WA_Borderless, TRUE,
                                      WA_Activate, FALSE, WA_RMBTrap, TRUE, TAG_DONE);
    if (!w)
        return 21;
    struct RastPort *rp = w->RPort;
    SetAPen(rp, 2);
    RectFill(rp, 0, 0, AN - 1, AL - 1);
    ClipBlit(rp, 1, 1, rp, 1, 1, 5, 3, 0x0A);
    ClipBlit(rp, 8, 1, rp, 8, 1, 4, 4, 0x00);
    ClipBlit(rp, 14, 0, rp, 14, 2, 3, 2, 0xC0);
    static char fila[AN + 2];
    for (int y = 0; y < AL; y++) {
        for (int x = 0; x < AN; x++)
            fila[x] = '0' + ReadPixel(rp, x, y);
        fila[AN] = '\n';
        fila[AN + 1] = 0;
        PutStr((CONST_STRPTR)fila);
    }
    CloseWindow(w);
    return 0;
}
