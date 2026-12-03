/*
    La caja Amiga: VideoControl (VTAG_VIEWPORTEXTRA_GET) y GfxLookUp de graphics.library. El pedidor de ficheros de
    reqtools.library (el botón Add de HippoPlayer) pide la ViewPortExtra de la pantalla para saber lo que se ve de ella
    (su DisplayClip); sin ella no abría su ventana. Es una prueba del oráculo: la misma salida en la caja y en un Amiga
    de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Con la pantalla de Workbench: lo que devuelve
    VideoControl, que la ViewPortExtra apunta a su ViewPort, que su DisplayClip empieza en (0, 0) y mide la pantalla
    como poco, qué da GfxLookUp y que pedirla dos veces da la misma.
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <graphics/gfxbase.h>
#include <graphics/videocontrol.h>
#include <graphics/view.h>
#include <intuition/intuition.h>
#include <intuition/screens.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/graphics.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct GfxBase *GfxBase;
struct IntuitionBase *IntuitionBase;

static void escribe(const char *f, LONG a, LONG b)
{
    LONG v[2] = { a, b };
    VPrintf((CONST_STRPTR)f, v);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 39);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 39);
    if (!DOSBase || !GfxBase || !IntuitionBase)
        return 20;
    struct Screen *s = LockPubScreen(NULL);
    if (!s)
        return 21;
    struct ViewPort *vp = &s->ViewPort;
    struct TagItem t[2] = { { VTAG_VIEWPORTEXTRA_GET, 0 }, { TAG_DONE, 0 } };
    ULONG r = VideoControl(vp->ColorMap, t);
    struct ViewPortExtra *vpe = (struct ViewPortExtra *)t[0].ti_Data;
    escribe("VideoControl(VIEWPORTEXTRA_GET): %ld, con ViewPortExtra: %ld\n", r, vpe != NULL);
    if (vpe) {
        struct Rectangle *c = &vpe->DisplayClip;
        escribe("su ViewPort es el de la pantalla: %ld; es NULL: %ld\n", vpe->ViewPort == vp, vpe->ViewPort == NULL);
        escribe("DisplayClip desde (0, 0): %ld; mide la pantalla como poco: %ld\n", c->MinX == 0 && c->MinY == 0,
                c->MaxX - c->MinX + 1 >= s->Width && c->MaxY - c->MinY + 1 >= s->Height);
        APTR g = GfxLookUp(vp);
        escribe("GfxLookUp da la misma: %ld; da NULL: %ld\n", (struct ViewPortExtra *)g == vpe, g == NULL);
        struct TagItem t2[2] = { { VTAG_VIEWPORTEXTRA_GET, 0 }, { TAG_DONE, 0 } };
        VideoControl(vp->ColorMap, t2);
        escribe("otra vez, la misma: %ld\n", t2[0].ti_Data == (ULONG)vpe, 0);
    }
    /* Otra de preguntar (el borde en blanco) y una que no existe. */
    struct TagItem t3[2] = { { VTAG_BORDERBLANK_GET, 0 }, { TAG_DONE, 0 } };
    escribe("VideoControl(BORDERBLANK_GET): %ld\n", VideoControl(vp->ColorMap, t3), 0);
    struct TagItem t4[2] = { { TAG_USER + 0x7777, 0 }, { TAG_DONE, 0 } };
    escribe("VideoControl(una que no existe): %ld\n", VideoControl(vp->ColorMap, t4), 0);
    UnlockPubScreen(NULL, s);
    PutStr((CONST_STRPTR)"fin\n");
    return 0;
}
