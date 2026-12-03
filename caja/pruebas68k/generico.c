/*
    La caja Amiga: CreateGadgetA de gadtools.library con GENERIC_KIND, el gadget que dibuja el programa (los pedidores
    de reqtools.library, como el del botón Add de HippoPlayer, se hacen con ellos). Es una prueba del oráculo: la misma
    salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Lo que queda en la
    struct Gadget, con texto y sin él, y que se enlaza detrás del anterior.
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <intuition/intuition.h>
#include <libraries/gadtools.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/gadtools.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct IntuitionBase *IntuitionBase;
struct Library *GadToolsBase;

static void escribe(const char *f, LONG a, LONG b)
{
    LONG v[2] = { a, b };
    VPrintf((CONST_STRPTR)f, v);
}

static void cuenta(const char *que, struct Gadget *g)
{
    escribe("%s: creado %ld\n", (LONG)que, g != NULL);
    if (!g)
        return;
    escribe("  sitio %ld,%ld\n", g->LeftEdge, g->TopEdge);
    escribe("  medida %ld x %ld\n", g->Width, g->Height);
    escribe("  Flags $%lx, Activation $%lx\n", g->Flags, g->Activation);
    escribe("  GadgetType $%lx, GadgetID %ld\n", g->GadgetType, g->GadgetID);
    escribe("  GadgetRender %ld, SelectRender %ld\n", g->GadgetRender != NULL, g->SelectRender != NULL);
    escribe("  GadgetText %ld, SpecialInfo %ld\n", g->GadgetText != NULL, g->SpecialInfo != NULL);
    escribe("  MutualExclude %ld, UserData $%lx\n", g->MutualExclude, (LONG)g->UserData);
    if (g->GadgetText) {
        struct IntuiText *t = g->GadgetText;
        escribe("  su texto: \"%s\", siguiente %ld\n", (LONG)t->IText, t->NextText != NULL);
    }
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    GadToolsBase = OpenLibrary((CONST_STRPTR)"gadtools.library", 37);
    if (!DOSBase || !IntuitionBase || !GadToolsBase)
        return 20;
    struct Screen *s = LockPubScreen(NULL);
    if (!s)
        return 21;
    APTR vi = GetVisualInfoA(s, NULL);
    struct Gadget *lista = NULL;
    struct Gadget *ctx = CreateContext(&lista);
    if (!vi || !ctx)
        return 22;
    struct NewGadget ng = { 0 };
    ng.ng_LeftEdge = 10;
    ng.ng_TopEdge = 20;
    ng.ng_Width = 30;
    ng.ng_Height = 12;
    ng.ng_GadgetText = (UBYTE *)"Hola";
    ng.ng_TextAttr = s->Font;
    ng.ng_GadgetID = 7;
    ng.ng_Flags = PLACETEXT_IN;
    ng.ng_VisualInfo = vi;
    ng.ng_UserData = (APTR)0x1234;
    struct Gadget *g = CreateGadgetA(GENERIC_KIND, ctx, &ng, NULL);
    cuenta("con texto", g);
    escribe("detras del contexto: %ld\n", g && ctx->NextGadget == g, 0);
    ng.ng_GadgetText = NULL;
    ng.ng_GadgetID = 8;
    ng.ng_LeftEdge = 50;
    struct Gadget *g2 = g ? CreateGadgetA(GENERIC_KIND, g, &ng, NULL) : NULL;
    cuenta("sin texto", g2);
    escribe("detras del primero: %ld\n", g2 && g->NextGadget == g2, 0);
    FreeGadgets(lista);
    FreeVisualInfo(vi);
    UnlockPubScreen(NULL, s);
    PutStr((CONST_STRPTR)"fin\n");
    return 0;
}
