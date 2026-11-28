/*
    La caja Amiga: los sucesos de entrada por commodities.library. Un broker con una tecla (Ctrl+Alt+K: filtro,
    remitente y traductor a nada) y otra que señala a la tarea (Ctrl+Alt+J), y sucesos metidos con AddIEvents: lo que
    llega al puerto (CxMsgType, CxMsgID y el suceso de CxMsgData) y las señales. Es una prueba del oráculo: la misma
    salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart y la commodities.library de un AmigaOS;
    tools/emu_run.py de Dash).
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <devices/inputevent.h>
#include <libraries/commodities.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/commodities.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct Library *CxBase;

static void escribe(const char *f, LONG a, LONG b, LONG c)
{
    LONG v[3] = { a, b, c };
    VPrintf((CONST_STRPTR)f, v);
}

static struct InputEvent ie;
static struct MsgPort *puerto;

static void mete(const char *que, UWORD codigo, UWORD calif)
{
    ie.ie_NextEvent = NULL;
    ie.ie_Class = IECLASS_RAWKEY;
    ie.ie_SubClass = 0;
    ie.ie_Code = codigo;
    ie.ie_Qualifier = calif;
    AddIEvents(&ie);
    LONG n = 0;
    for (int i = 0; i < 25; i++) {
        Delay(2);
        CxMsg *m;
        while ((m = (CxMsg *)GetMsg(puerto))) {
            struct InputEvent *e = (struct InputEvent *)CxMsgData(m);
            escribe("%s: mensaje tipo %ld, id %ld", (LONG)que, CxMsgType(m), CxMsgID(m));
            if (e)
                escribe(", suceso clase %ld, codigo $%lx, calificador $%lx", e->ie_Class, e->ie_Code, e->ie_Qualifier & 0x7fff);
            escribe("\n", 0, 0, 0);
            ReplyMsg((struct Message *)m);
            n++;
        }
    }
    if (n == 0)
        escribe("%s: nada\n", (LONG)que, 0, 0);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    CxBase = OpenLibrary((CONST_STRPTR)"commodities.library", 37);
    if (!DOSBase || !CxBase)
        return 20;
    puerto = CreateMsgPort();
    BYTE senal = AllocSignal(-1);
    struct NewBroker nb = { NB_VERSION, (STRPTR) "cx2", (STRPTR) "cx2", (STRPTR) "prueba", NBU_UNIQUE, 0, 0, puerto, 0 };
    CxObj *br = CxBroker(&nb, NULL);
    CxObj *f = CreateCxObj(CX_FILTER, (LONG) "ctrl alt k", 0);
    AttachCxObj(br, f);
    AttachCxObj(f, CreateCxObj(CX_SEND, (LONG)puerto, 7));
    AttachCxObj(f, CreateCxObj(CX_TRANSLATE, 0, 0));
    CxObj *f2 = CreateCxObj(CX_FILTER, (LONG) "ctrl alt j", 0);
    AttachCxObj(br, f2);
    AttachCxObj(f2, CreateCxObj(CX_SIGNAL, (LONG)FindTask(NULL), senal));
    escribe("errores: %ld\n", CxObjError(br) | CxObjError(f) | CxObjError(f2), 0, 0);
    mete("inactivo, ctrl alt k", 0x27, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    ActivateCxObj(br, 1);
    mete("ctrl alt k", 0x27, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    mete("ctrl alt k (alt derecho)", 0x27, IEQUALIFIER_CONTROL | IEQUALIFIER_RALT);
    mete("k sola", 0x27, 0);
    mete("ctrl alt k al soltar", 0x27 | IECODE_UP_PREFIX, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    SetSignal(0, 1L << senal);
    mete("ctrl alt j", 0x26, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    escribe("ctrl alt j: la senal llego %ld\n", (SetSignal(0, 1L << senal) & (1L << senal)) != 0, 0, 0);
    ActivateCxObj(f, 0);
    mete("filtro apagado, ctrl alt k", 0x27, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    ActivateCxObj(f, 1);
    ActivateCxObj(br, 0);
    mete("broker apagado, ctrl alt k", 0x27, IEQUALIFIER_CONTROL | IEQUALIFIER_LALT);
    DeleteCxObjAll(br);
    FreeSignal(senal);
    DeleteMsgPort(puerto);
    CloseLibrary(CxBase);
    return 0;
}
