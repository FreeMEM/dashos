/*
    La caja Amiga: LoadView, EraseRect y TextFit de graphics.library (las piden ProTracker 4.1 y Directory Opus 5). Es
    una prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py
    de Dash).
    - LoadView: lo que queda en GfxBase->ActiView con NULL y al volver a la de antes.
    - EraseRect: en un RastPort sin capa (un mapa de 2 planos) y en el de una ventana sin borde (su capa, con el
      relleno de serie): los puntos que quedan.
    - TextFit: cuántas letras de topaz 8 caben en un ancho y un alto, hacia delante y hacia atrás, con y sin el
      rectángulo que limita, y en negrita; y lo que deja en la TextExtent.
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <graphics/gfx.h>
#include <graphics/gfxbase.h>
#include <graphics/rastport.h>
#include <graphics/text.h>
#include <graphics/view.h>
#include <intuition/intuition.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/graphics.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct GfxBase *GfxBase;
struct IntuitionBase *IntuitionBase;

static void escribe(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

static void vuelca(const char *que, struct RastPort *rp, int an, int al)
{
    static char fila[66];
    escribe("%s:\n", (LONG)que, 0, 0, 0);
    for (int y = 0; y < al; y++) {
        for (int x = 0; x < an; x++)
            fila[x] = '0' + ReadPixel(rp, x, y);
        fila[an] = '\n';
        fila[an + 1] = 0;
        PutStr((CONST_STRPTR)fila);
    }
}

/* --- LoadView --- */

static void load_view(void)
{
    struct View *antes = GfxBase->ActiView;
    LoadView(NULL);
    WaitTOF();
    WaitTOF();
    escribe("LoadView(NULL): ActiView nula %ld\n", GfxBase->ActiView == NULL, 0, 0, 0);
    LoadView(antes);
    WaitTOF();
    escribe("LoadView(la de antes): ActiView como antes %ld\n", GfxBase->ActiView == antes, 0, 0, 0);
}

/* --- EraseRect --- */

#define AN 24
#define AL 8

static void erase_sin_capa(void)
{
    struct BitMap bm;
    InitBitMap(&bm, 2, AN, AL);
    bm.Planes[0] = AllocRaster(AN, AL);
    bm.Planes[1] = AllocRaster(AN, AL);
    if (!bm.Planes[0] || !bm.Planes[1]) {
        escribe("EraseRect: sin memoria\n", 0, 0, 0, 0);
        return;
    }
    struct RastPort rp;
    InitRastPort(&rp);
    rp.BitMap = &bm;
    SetRast(&rp, 3);
    SetAPen(&rp, 2);
    SetBPen(&rp, 1);
    EraseRect(&rp, 2, 1, 9, 4);
    EraseRect(&rp, 20, 6, 20, 6);
    /* Al revés (xmax < xmin): */
    EraseRect(&rp, 15, 2, 12, 5);
    vuelca("EraseRect sin capa (SetRast 3, plumas 2 y 1)", &rp, AN, AL);
    escribe("las plumas quedan: %ld %ld\n", rp.FgPen, rp.BgPen, 0, 0);
    FreeRaster(bm.Planes[0], AN, AL);
    FreeRaster(bm.Planes[1], AN, AL);
}

static void erase_ventana(void)
{
    struct Window *w = OpenWindowTags(NULL, WA_Left, 40, WA_Top, 40, WA_Width, AN, WA_Height, AL, WA_Borderless, TRUE,
                                      WA_Activate, FALSE, WA_RMBTrap, TRUE, TAG_DONE);
    if (!w) {
        escribe("EraseRect: no se abre la ventana\n", 0, 0, 0, 0);
        return;
    }
    struct RastPort *rp = w->RPort;
    SetAPen(rp, 2);
    RectFill(rp, 0, 0, AN - 1, AL - 1);
    SetAPen(rp, 1);
    EraseRect(rp, 3, 2, 10, 5);
    EraseRect(rp, 18, 0, 30, 3);
    vuelca("EraseRect en una ventana sin borde (RectFill 2)", rp, AN, AL);
    CloseWindow(w);
}

/* --- TextFit --- */

static void fit(struct RastPort *rp, const char *que, STRPTR s, ULONG n, struct TextExtent *lim, LONG dir, ULONG an,
                ULONG al)
{
    struct TextExtent te;
    te.te_Width = te.te_Height = 0x7777;
    te.te_Extent.MinX = te.te_Extent.MinY = te.te_Extent.MaxX = te.te_Extent.MaxY = 0x7777;
    ULONG r = TextFit(rp, s, n, &te, lim, dir, an, al);
    escribe("TextFit %s: %ld", (LONG)que, r, 0, 0);
    escribe(" ancho %ld alto %ld", te.te_Width, te.te_Height, 0, 0);
    escribe(" (%ld,%ld)-", te.te_Extent.MinX, te.te_Extent.MinY, 0, 0);
    escribe("(%ld,%ld)\n", te.te_Extent.MaxX, te.te_Extent.MaxY, 0, 0);
}

static void extent(struct RastPort *rp, const char *que, STRPTR s, ULONG n)
{
    struct TextExtent te;
    te.te_Width = te.te_Height = 0x7777;
    te.te_Extent.MinX = te.te_Extent.MinY = te.te_Extent.MaxX = te.te_Extent.MaxY = 0x7777;
    TextExtent(rp, s, n, &te);
    escribe("TextExtent %s: ancho %ld alto %ld", (LONG)que, te.te_Width, te.te_Height, 0);
    escribe(" (%ld,%ld)-", te.te_Extent.MinX, te.te_Extent.MinY, 0, 0);
    escribe("(%ld,%ld)\n", te.te_Extent.MaxX, te.te_Extent.MaxY, 0, 0);
}

static void text_fit(void)
{
    struct TextAttr ta = { (STRPTR)"topaz.font", 8, 0, 0 };
    struct TextFont *f = OpenFont(&ta);
    if (!f) {
        escribe("TextFit: sin topaz 8\n", 0, 0, 0, 0);
        return;
    }
    struct RastPort rp;
    InitRastPort(&rp);
    SetFont(&rp, f);
    STRPTR s = (STRPTR)"Hola mundo";
    extent(&rp, "Hola", s, 4);
    extent(&rp, "0 letras", s, 0);
    fit(&rp, "40x8", s, 10, NULL, 1, 40, 8);
    fit(&rp, "44x8", s, 10, NULL, 1, 44, 8);
    fit(&rp, "1000x100", s, 10, NULL, 1, 1000, 100);
    fit(&rp, "0x8", s, 10, NULL, 1, 0, 8);
    fit(&rp, "7x8", s, 10, NULL, 1, 7, 8);
    fit(&rp, "8x8", s, 10, NULL, 1, 8, 8);
    fit(&rp, "40x7", s, 10, NULL, 1, 40, 7);
    fit(&rp, "0 letras", s, 0, NULL, 1, 40, 8);
    fit(&rp, "hacia atras 24x8", s + 9, 10, NULL, -1, 24, 8);
    struct TextExtent lim;
    lim.te_Width = 1000;
    lim.te_Height = 100;
    lim.te_Extent.MinX = 0;
    lim.te_Extent.MinY = -6;
    lim.te_Extent.MaxX = 23;
    lim.te_Extent.MaxY = 1;
    fit(&rp, "limite (0,-6)-(23,1)", s, 10, &lim, 1, 1000, 100);
    lim.te_Extent.MinY = -5;
    fit(&rp, "limite (0,-5)-(23,1)", s, 10, &lim, 1, 1000, 100);
    lim.te_Extent.MinY = -6;
    lim.te_Extent.MaxY = 2;
    lim.te_Extent.MaxX = 100;
    fit(&rp, "limite (0,-6)-(100,2) y 30x8", s, 10, &lim, 1, 30, 8);
    lim.te_Width = 24;
    lim.te_Height = 8;
    lim.te_Extent.MinX = -100;
    lim.te_Extent.MinY = -100;
    lim.te_Extent.MaxX = 100;
    lim.te_Extent.MaxY = 100;
    fit(&rp, "limite 24x8 (-100,-100)-(100,100)", s, 10, &lim, 1, 1000, 100);
    lim.te_Extent.MinX = 1;
    lim.te_Extent.MaxX = 1000;
    lim.te_Width = 1000;
    lim.te_Height = 100;
    fit(&rp, "limite (1,-100)-(1000,100)", s, 10, &lim, 1, 1000, 100);
    lim.te_Extent.MinX = 0;
    lim.te_Extent.MinY = -6;
    lim.te_Extent.MaxX = 24;
    lim.te_Extent.MaxY = 1;
    fit(&rp, "limite (0,-6)-(24,1)", s, 10, &lim, 1, 1000, 100);
    lim.te_Extent.MaxY = 0;
    fit(&rp, "limite (0,-6)-(24,0)", s, 10, &lim, 1, 1000, 100);
    escribe("AskSoftStyle: %ld\n", AskSoftStyle(&rp), 0, 0, 0);
    escribe("SetSoftStyle(negrita): %ld\n", SetSoftStyle(&rp, FSF_BOLD, FSF_BOLD | FSF_ITALIC | FSF_UNDERLINED), 0, 0, 0);
    escribe("  AlgoStyle %ld\n", rp.AlgoStyle, 0, 0, 0);
    lim.te_Width = 32;
    lim.te_Extent.MinX = -100;
    lim.te_Extent.MinY = -100;
    lim.te_Extent.MaxX = 100;
    lim.te_Extent.MaxY = 100;
    fit(&rp, "negrita limite 32x100", s, 10, &lim, 1, 1000, 100);
    extent(&rp, "negrita Hola", s, 4);
    extent(&rp, "negrita 0 letras", s, 0);
    fit(&rp, "negrita 40x8", s, 10, NULL, 1, 40, 8);
    fit(&rp, "negrita 41x8", s, 10, NULL, 1, 41, 8);
    escribe("SetSoftStyle(cursiva): %ld\n", SetSoftStyle(&rp, FSF_ITALIC, FSF_BOLD | FSF_ITALIC | FSF_UNDERLINED), 0, 0, 0);
    escribe("SetSoftStyle(subrayado, solo eso): %ld\n", SetSoftStyle(&rp, 0xFF, FSF_UNDERLINED), 0, 0, 0);
    escribe("  AlgoStyle %ld\n", rp.AlgoStyle, 0, 0, 0);
    escribe("SetSoftStyle(todo): %ld\n", SetSoftStyle(&rp, 0xFF, 0xFF), 0, 0, 0);
    escribe("  AlgoStyle %ld\n", rp.AlgoStyle, 0, 0, 0);
    SetSoftStyle(&rp, FSF_ITALIC, 0xFF);
    fit(&rp, "cursiva 40x8", s, 10, NULL, 1, 40, 8);
    extent(&rp, "cursiva Hola", s, 4);
    extent(&rp, "cursiva 0 letras", s, 0);
    rp.TxSpacing = 2;
    SetSoftStyle(&rp, 0, FSF_BOLD | FSF_ITALIC | FSF_UNDERLINED);
    escribe("  AlgoStyle %ld\n", rp.AlgoStyle, 0, 0, 0);
    extent(&rp, "TxSpacing 2 Hola", s, 4);
    fit(&rp, "TxSpacing 2 40x8", s, 10, NULL, 1, 40, 8);
    /* SetFont quita el estilo del algoritmo. */
    SetSoftStyle(&rp, FSF_BOLD, 0xFF);
    SetFont(&rp, f);
    escribe("tras SetFont: AlgoStyle %ld\n", rp.AlgoStyle, 0, 0, 0);
    CloseFont(f);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !GfxBase || !IntuitionBase)
        return 20;
    load_view();
    erase_sin_capa();
    erase_ventana();
    text_fit();
    return 0;
}
