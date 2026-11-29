/*
    La caja Amiga: el dibujo de los gadgets clásicos de intuition (ni de GadTools ni BOOPSI): su GadgetRender (un Border,
    o una Image con GFLG_GADGIMAGE) y su GadgetText (IntuiText), al abrir la ventana con ellos (WA_Gadgets) y con
    RefreshGList. HippoPlayer escribe así las letras de sus botones. Es una prueba del oráculo: la misma salida en la
    caja y en un Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash).
*/
#include <exec/types.h>
#include <exec/memory.h>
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

#define AN 48
#define AL 22

static WORD puntos[] = { 0, 0, 13, 0, 13, 9, 0, 9, 0, 0 };
static struct Border borde = { 0, 0, 3, 0, JAM1, 5, puntos, NULL };
static struct TextAttr topaz = { (STRPTR)"topaz.font", 8, 0, 0 };
/* Un espacio en JAM2 con la pluma B 2: un bloque de 8 x 8 donde va el texto (la forma de las letras de la topaz de la
   caja no es la del Kickstart). */
static struct IntuiText texto = { 1, 2, JAM2, 3, 1, &topaz, (UBYTE *)" ", NULL };
static UWORD __attribute__((aligned(2))) datos[] = { 0xF000, 0x9000, 0x9000, 0xF000, 0x0F00, 0x0F00, 0x0F00, 0x0F00 };

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !GfxBase || !IntuitionBase)
        return 20;
    UWORD *chip = AllocMem(sizeof datos, MEMF_CHIP);
    if (!chip)
        return 21;
    CopyMem(datos, chip, sizeof datos);
    static struct Image imagen = { 0, 0, 8, 4, 2, NULL, 3, 0, NULL };
    imagen.ImageData = chip;
    static struct Gadget g2 = { NULL, 20, 12, 8, 4, GFLG_GADGIMAGE, GACT_RELVERIFY, GTYP_BOOLGADGET, &imagen, NULL, NULL,
                                0, NULL, 2, NULL };
    static struct Gadget g1 = { &g2, 2, 1, 14, 10, GFLG_GADGHCOMP, GACT_RELVERIFY, GTYP_BOOLGADGET, &borde, NULL, &texto,
                                0, NULL, 1, NULL };
    struct Window *w = OpenWindowTags(NULL, WA_Left, 40, WA_Top, 40, WA_Width, AN, WA_Height, AL, WA_Borderless, TRUE,
                                      WA_Gadgets, (ULONG)&g1, WA_Activate, FALSE, WA_RMBTrap, TRUE, TAG_DONE);
    if (!w)
        return 22;
    static char fila[AN + 2];
    for (int vez = 0; vez < 2; vez++) {
        if (vez == 1) {
            SetRast(w->RPort, 0);
            RefreshGList(&g1, w, NULL, -1);
            PutStr((CONST_STRPTR)"tras SetRast y RefreshGList:\n");
        }
        for (int y = 0; y < AL; y++) {
            for (int x = 0; x < AN; x++)
                fila[x] = '0' + ReadPixel(w->RPort, x, y);
            fila[AN] = '\n';
            fila[AN + 1] = 0;
            PutStr((CONST_STRPTR)fila);
        }
    }
    RemoveGList(w, &g1, -1);
    CloseWindow(w);
    FreeMem(chip, sizeof datos);
    return 0;
}
