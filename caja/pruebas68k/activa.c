/*
    La caja Amiga: ActivateGadget de intuition.library sobre gadgets de GadTools (reqtools.library la llama para poner
    el cursor en el campo de texto de sus pedidores). Es una prueba del oráculo: la misma salida en la caja y en un Amiga
    de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Lo que devuelve con un campo de texto, uno de
    números, un botón y un campo desactivado, y dónde queda el cursor del campo.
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

static struct Gadget *nuevo(ULONG tipo, struct Gadget *prev, APTR vi, struct TextAttr *ta, WORD y, UWORD id, struct TagItem *t)
{
    struct NewGadget ng = { 10, y, 200, 14, (UBYTE *)"", ta, id, 0, vi, NULL };
    return CreateGadgetA(tipo, prev, &ng, t);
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
    struct Gadget *g = CreateContext(&lista);
    if (!vi || !g)
        return 22;
    struct TextAttr *ta = s->Font;
    struct TagItem t_texto[] = { { GTST_String, (ULONG)"hola mundo" }, { GTST_MaxChars, 40 }, { TAG_DONE, 0 } };
    struct Gadget *texto = g = nuevo(STRING_KIND, g, vi, ta, 20, 1, t_texto);
    struct TagItem t_num[] = { { GTIN_Number, 1234 }, { TAG_DONE, 0 } };
    struct Gadget *numero = g = nuevo(INTEGER_KIND, g, vi, ta, 40, 2, t_num);
    struct Gadget *boton = g = nuevo(BUTTON_KIND, g, vi, ta, 60, 3, NULL);
    struct TagItem t_apagado[] = { { GTST_String, (ULONG)"apagado" }, { GA_Disabled, TRUE }, { TAG_DONE, 0 } };
    struct Gadget *apagado = g = nuevo(STRING_KIND, g, vi, ta, 80, 4, t_apagado);
    if (!texto || !numero || !boton || !apagado)
        return 23;
    struct TagItem tw[] = { { WA_Left, 20 }, { WA_Top, 20 }, { WA_Width, 240 }, { WA_Height, 110 },
                            { WA_Title, (ULONG)"activa" }, { WA_Activate, TRUE }, { WA_Gadgets, (ULONG)lista },
                            { WA_IDCMP, IDCMP_GADGETUP }, { WA_DragBar, TRUE }, { TAG_DONE, 0 } };
    struct Window *w = OpenWindowTagList(NULL, tw);
    if (!w)
        return 24;
    GT_RefreshWindow(w, NULL);
    UnlockPubScreen(NULL, s);
    /* La ventana se activa por input.device: un momento. */
    Delay(25);
    struct StringInfo *si = (struct StringInfo *)texto->SpecialInfo;
    escribe("ventana activa: %ld\n", (w->Flags & WFLG_WINDOWACTIVE) != 0, 0);
    escribe("cursor del texto antes: %ld de %ld\n", si->BufferPos, si->NumChars);
    escribe("texto: %ld\n", ActivateGadget(texto, w, NULL) != 0, 0);
    Delay(5);
    escribe("cursor del texto: %ld de %ld\n", si->BufferPos, si->NumChars);
    escribe("texto seleccionado: %ld\n", (texto->Flags & GFLG_SELECTED) != 0, 0);
    escribe("numero: %ld\n", ActivateGadget(numero, w, NULL) != 0, 0);
    Delay(5);
    escribe("boton: %ld\n", ActivateGadget(boton, w, NULL) != 0, 0);
    escribe("apagado: %ld\n", ActivateGadget(apagado, w, NULL) != 0, 0);
    Delay(5);
    CloseWindow(w);
    FreeGadgets(lista);
    FreeVisualInfo(vi);
    escribe("fin\n", 0, 0);
    return 0;
}
