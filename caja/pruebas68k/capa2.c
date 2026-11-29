/*
    La caja Amiga: LockLayerRom, UnlockLayerRom y AttemptLockLayerRom de graphics.library (ProTracker 4.1 pinta su
    pantalla RTG tras AttemptLockLayerRom). Es una prueba del oráculo: la misma salida en la caja y en un Amiga de
    verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Lo que devuelve AttemptLockLayerRom con la capa de una
    ventana, libre y ya cerrada por la misma tarea (los cerrojos de capa se anidan), y que todo se suelta.
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <graphics/clip.h>
#include <graphics/layers.h>
#include <intuition/intuition.h>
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
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !GfxBase || !IntuitionBase)
        return 20;
    struct Window *w = OpenWindowTags(NULL, WA_Width, 100, WA_Height, 50, WA_Activate, FALSE, TAG_DONE);
    if (!w)
        return 21;
    struct Layer *l = w->WLayer;
    escribe("AttemptLockLayerRom (libre): %ld\n", AttemptLockLayerRom(l) != 0, 0);
    escribe("AttemptLockLayerRom (ya de la tarea): %ld\n", AttemptLockLayerRom(l) != 0, 0);
    UnlockLayerRom(l);
    UnlockLayerRom(l);
    LockLayerRom(l);
    UnlockLayerRom(l);
    escribe("AttemptLockLayerRom (suelta otra vez): %ld\n", AttemptLockLayerRom(l) != 0, 0);
    UnlockLayerRom(l);
    CloseWindow(w);
    PutStr((CONST_STRPTR)"fin\n");
    return 0;
}
