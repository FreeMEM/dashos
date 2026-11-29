/*
    La caja Amiga: DrawImageState, ObtainGIRPort y ReleaseGIRPort de intuition.library (Directory Opus 5 llama a las
    dos primeras). Es una prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el
    Kickstart; tools/emu_run.py de Dash).
    - DrawImageState con una Image de siempre (no BOOPSI) en un RastPort sin capa, en varios estados: los puntos.
    - DrawImageState y DrawImage con una imagen BOOPSI de una clase de usuario: el IM_DRAW que le llega.
    - ObtainGIRPort(NULL), y dentro del GM_RENDER de un gadget de usuario: cómo es el RastPort que da.
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <graphics/gfx.h>
#include <graphics/rastport.h>
#include <intuition/intuition.h>
#include <intuition/classes.h>
#include <intuition/classusr.h>
#include <intuition/imageclass.h>
#include <intuition/gadgetclass.h>
#include <intuition/screens.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/graphics.h>
#include <proto/intuition.h>
#include <proto/utility.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct GfxBase *GfxBase;
struct IntuitionBase *IntuitionBase;
struct Library *UtilityBase;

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

static ULONG do_super(Class *cl, Object *o, Msg m)
{
    return CallHookPkt((struct Hook *)cl->cl_Super, o, m);
}

/* --- 1. Una Image de siempre --- */

static UWORD __attribute__((aligned(2))) datos[] = {
    0xF0F0, 0xF0F0, 0x0F0F, 0x0F0F, /* plano 0 */
    0xFF00, 0x00FF, 0xFF00, 0x00FF, /* plano 1 */
};

#define AN 20
#define AL 6

static void imagen_normal(struct DrawInfo *dri)
{
    struct BitMap bm;
    InitBitMap(&bm, 2, AN, AL);
    bm.Planes[0] = AllocRaster(AN, AL);
    bm.Planes[1] = AllocRaster(AN, AL);
    if (!bm.Planes[0] || !bm.Planes[1])
        return;
    UWORD *chip = AllocMem(sizeof datos, MEMF_CHIP);
    if (!chip)
        return;
    CopyMem(datos, chip, sizeof datos);
    struct Image im = { 1, 1, 16, 4, 2, chip, 3, 0, NULL };
    struct RastPort rp;
    InitRastPort(&rp);
    rp.BitMap = &bm;
    static const struct { ULONG estado; const char *que; } estados[] = {
        { IDS_NORMAL, "DrawImageState normal" },
        { IDS_SELECTED, "DrawImageState seleccionada" },
        { IDS_DISABLED, "DrawImageState desactivada" },
        { IDS_INACTIVENORMAL, "DrawImageState inactiva" },
    };
    for (int k = 0; k < 4; k++) {
        SetRast(&rp, 0);
        SetAPen(&rp, 3);
        DrawImageState(&rp, &im, 2, 0, estados[k].estado, dri);
        vuelca(estados[k].que, &rp, AN, AL);
    }
    escribe("las plumas quedan: %ld %ld %ld\n", rp.FgPen, rp.BgPen, rp.DrawMode, 0);
    FreeMem(chip, sizeof datos);
    FreeRaster(bm.Planes[0], AN, AL);
    FreeRaster(bm.Planes[1], AN, AL);
}

/* --- 2. Una imagen BOOPSI de usuario --- */

static struct {
    LONG veces;
    ULONG metodo;
    struct RastPort *rp;
    LONG x, y;
    ULONG estado;
    struct DrawInfo *dri;
} visto;

static ULONG disp_imagen(Class *cl __asm("a0"), Object *o __asm("a2"), Msg msg __asm("a1"))
{
    if (msg->MethodID == IM_DRAW || msg->MethodID == IM_DRAWFRAME) {
        struct impDraw *d = (struct impDraw *)msg;
        visto.veces++;
        visto.metodo = msg->MethodID;
        visto.rp = d->imp_RPort;
        visto.x = d->imp_Offset.X;
        visto.y = d->imp_Offset.Y;
        visto.estado = d->imp_State;
        visto.dri = d->imp_DrInfo;
        return 0;
    }
    return do_super(cl, o, msg);
}

static void mira_imagen(const char *que, struct RastPort *rp, struct DrawInfo *dri)
{
    escribe("%s: %ld IM_DRAW, metodo %lx,", (LONG)que, visto.veces, visto.metodo, 0);
    escribe(" su RastPort %ld, en (%ld,%ld),", visto.rp == rp, visto.x, visto.y, 0);
    escribe(" estado %ld, DrawInfo %ld (nula %ld)\n", visto.estado, visto.dri == dri, visto.dri == NULL, 0);
    visto.veces = 0;
}

static void imagen_boopsi(struct DrawInfo *dri)
{
    Class *cl = MakeClass(NULL, (ClassID)"imageclass", NULL, 0, 0);
    if (!cl)
        return;
    *(APTR *)&cl->cl_Dispatcher.h_Entry = (APTR)disp_imagen;
    struct TagItem t[] = { { IA_Left, 2 }, { IA_Top, 1 }, { IA_Width, 10 }, { IA_Height, 5 }, { TAG_DONE, 0 } };
    struct Image *im = (struct Image *)NewObjectA(cl, NULL, t);
    if (!im) {
        FreeClass(cl);
        return;
    }
    struct RastPort rp;
    InitRastPort(&rp);
    DrawImageState(&rp, im, 10, 20, IDS_SELECTED, dri);
    mira_imagen("DrawImageState seleccionada", &rp, dri);
    DrawImageState(&rp, im, -3, 4, IDS_DISABLED, NULL);
    mira_imagen("DrawImageState desactivada sin DrawInfo", &rp, NULL);
    DrawImage(&rp, im, 3, 4);
    mira_imagen("DrawImage", &rp, NULL);
    DisposeObject(im);
    FreeClass(cl);
}

/* --- 3. ObtainGIRPort --- */

static struct {
    LONG veces;
    LONG hay, es_el_suyo, es_el_de_la_ventana, misma_capa, mismo_mapa, misma_fuente, fuente_de_pantalla;
    LONG apen, bpen, modo, estilo;
    LONG otra_vez_igual;
} gir;

static struct Window *ventana;
static struct Screen *pantalla;

static ULONG disp_gadget(Class *cl __asm("a0"), Object *o __asm("a2"), Msg msg __asm("a1"))
{
    if (msg->MethodID == GM_RENDER) {
        struct gpRender *r = (struct gpRender *)msg;
        struct RastPort *p = ObtainGIRPort(r->gpr_GInfo);
        gir.veces++;
        gir.hay = p != NULL;
        if (p) {
            gir.es_el_suyo = p == r->gpr_RPort;
            gir.es_el_de_la_ventana = p == ventana->RPort;
            gir.misma_capa = p->Layer == ventana->RPort->Layer;
            gir.mismo_mapa = p->BitMap == ventana->RPort->BitMap;
            gir.misma_fuente = p->Font == ventana->RPort->Font;
            gir.fuente_de_pantalla = p->Font == pantalla->RastPort.Font;
            gir.apen = p->FgPen;
            gir.bpen = p->BgPen;
            gir.modo = p->DrawMode;
            gir.estilo = p->AlgoStyle;
            ReleaseGIRPort(p);
            struct RastPort *q = ObtainGIRPort(r->gpr_GInfo);
            gir.otra_vez_igual = q == p;
            ReleaseGIRPort(q);
        }
        return 0;
    }
    return do_super(cl, o, msg);
}

static void obtain_gir_port(void)
{
    escribe("ObtainGIRPort(NULL): %ld\n", (LONG)ObtainGIRPort(NULL), 0, 0, 0);
    ReleaseGIRPort(NULL);
    pantalla = LockPubScreen(NULL);
    if (!pantalla)
        return;
    ventana = OpenWindowTags(NULL, WA_Left, 30, WA_Top, 30, WA_Width, 120, WA_Height, 60, WA_PubScreen, (ULONG)pantalla,
                             WA_Activate, FALSE, WA_RMBTrap, TRUE, TAG_DONE);
    if (!ventana) {
        UnlockPubScreen(NULL, pantalla);
        return;
    }
    Class *cl = MakeClass(NULL, (ClassID)"gadgetclass", NULL, 0, 0);
    if (cl) {
        *(APTR *)&cl->cl_Dispatcher.h_Entry = (APTR)disp_gadget;
        struct TagItem t[] = { { GA_Left, 20 }, { GA_Top, 20 }, { GA_Width, 30 }, { GA_Height, 12 }, { TAG_DONE, 0 } };
        struct Gadget *g = (struct Gadget *)NewObjectA(cl, NULL, t);
        if (g) {
            SetAPen(ventana->RPort, 3);
            SetBPen(ventana->RPort, 2);
            SetDrMd(ventana->RPort, JAM2 | INVERSVID);
            SetSoftStyle(ventana->RPort, FSF_BOLD, FSF_BOLD);
            AddGadget(ventana, g, ~0);
            gir.veces = 0;
            RefreshGList(g, ventana, NULL, 1);
            Delay(5);
            escribe("GM_RENDER: %ld; ObtainGIRPort da uno %ld, el del mensaje %ld, el de la ventana %ld\n", gir.veces,
                    gir.hay, gir.es_el_suyo, gir.es_el_de_la_ventana);
            escribe("  su capa %ld, su mapa %ld, la fuente de la ventana %ld, la de la pantalla %ld\n", gir.misma_capa,
                    gir.mismo_mapa, gir.misma_fuente, gir.fuente_de_pantalla);
            escribe("  plumas %ld %ld, modo %ld, estilo %ld\n", gir.apen, gir.bpen, gir.modo, gir.estilo);
            escribe("  otra vez, el mismo %ld\n", gir.otra_vez_igual, 0, 0, 0);
            RemoveGadget(ventana, g);
            DisposeObject(g);
        }
        FreeClass(cl);
    }
    CloseWindow(ventana);
    UnlockPubScreen(NULL, pantalla);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    GfxBase = (struct GfxBase *)OpenLibrary((CONST_STRPTR)"graphics.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    UtilityBase = OpenLibrary((CONST_STRPTR)"utility.library", 37);
    if (!DOSBase || !GfxBase || !IntuitionBase || !UtilityBase)
        return 20;
    struct Screen *wb = LockPubScreen(NULL);
    struct DrawInfo *dri = wb ? GetScreenDrawInfo(wb) : NULL;
    imagen_normal(dri);
    imagen_boopsi(dri);
    if (dri)
        FreeScreenDrawInfo(wb, dri);
    if (wb)
        UnlockPubScreen(NULL, wb);
    obtain_gir_port();
    return 0;
}
