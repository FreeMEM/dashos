/*
    La caja Amiga: la cadena de entrada de input.device. Pone un manejador (IND_ADDHANDLER, prioridad 51, antes que
    intuition) que apunta los eventos que le llegan y se come los del botón izquierdo; abre una ventana que pide
    IDCMP_MOUSEBUTTONS e IDCMP_MOUSEMOVE y espera unos segundos (prueba.sh le da un clic y mueve el ratón con el
    compositor de mentira). Dice lo que vio el manejador y lo que le llegó a la ventana: el clic no le llega.
    Sin oráculo: en FS-UAE no hay quien haga el clic; lo esperado va escrito a mano en prueba.sh.
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <exec/interrupts.h>
#include <exec/io.h>
#include <devices/input.h>
#include <devices/inputevent.h>
#include <intuition/intuition.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/intuition.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct IntuitionBase *IntuitionBase;

static void escribe(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

#define MAX 64
static struct { UBYTE clase; UWORD codigo, calif; WORD x, y; } visto[MAX];
static volatile LONG vistos, botones, movimientos, teclas, datos_bien;

static struct InputEvent *manejador(struct InputEvent *lista __asm("a0"), APTR dato __asm("a1"))
{
    struct InputEvent *primero = NULL, **cola = &primero;
    if (dato == (APTR)0x1234ABCD)
        datos_bien++;
    for (struct InputEvent *e = lista; e; e = e->ie_NextEvent) {
        if (vistos < MAX) {
            visto[vistos].clase = e->ie_Class;
            visto[vistos].codigo = e->ie_Code;
            visto[vistos].calif = e->ie_Qualifier;
            visto[vistos].x = e->ie_X;
            visto[vistos].y = e->ie_Y;
            vistos++;
        }
        int boton = e->ie_Class == IECLASS_RAWMOUSE && (e->ie_Code & ~IECODE_UP_PREFIX) == IECODE_LBUTTON;
        if (boton)
            botones++;
        else if (e->ie_Class == IECLASS_RAWMOUSE)
            movimientos++;
        else if (e->ie_Class == IECLASS_RAWKEY)
            teclas++;
        if (!boton) {
            *cola = e;
            cola = &e->ie_NextEvent;
        }
    }
    *cola = NULL;
    return primero;
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    IntuitionBase = (struct IntuitionBase *)OpenLibrary((CONST_STRPTR)"intuition.library", 37);
    if (!DOSBase || !IntuitionBase)
        return 20;
    struct MsgPort *puerto = CreateMsgPort();
    struct IOStdReq *io = puerto ? (struct IOStdReq *)CreateIORequest(puerto, sizeof(struct IOStdReq)) : NULL;
    if (!io || OpenDevice((CONST_STRPTR)"input.device", 0, (struct IORequest *)io, 0) != 0) {
        PutStr((CONST_STRPTR)"manejador: no se abre input.device\n");
        return 21;
    }
    static struct Interrupt h;
    h.is_Node.ln_Type = NT_INTERRUPT;
    h.is_Node.ln_Pri = 51;
    h.is_Node.ln_Name = (char *)"prueba";
    h.is_Data = (APTR)0x1234ABCD;
    h.is_Code = (VOID (*)())manejador;
    io->io_Command = IND_ADDHANDLER;
    io->io_Data = &h;
    DoIO((struct IORequest *)io);
    escribe("manejador: IND_ADDHANDLER, error %ld\n", io->io_Error, 0, 0, 0);
    struct Window *w = OpenWindowTags(NULL, WA_Left, 40, WA_Top, 40, WA_InnerWidth, 200, WA_InnerHeight, 100,
                                      WA_Title, (ULONG) "manejador", WA_IDCMP, IDCMP_MOUSEBUTTONS | IDCMP_MOUSEMOVE,
                                      WA_ReportMouse, TRUE, WA_Activate, TRUE, WA_RMBTrap, TRUE, TAG_DONE);
    LONG clics = 0, movidos = 0;
    if (w) {
        for (int i = 0; i < 40; i++) {
            Delay(5);
            struct IntuiMessage *m;
            while ((m = (struct IntuiMessage *)GetMsg(w->UserPort))) {
                if (m->Class == IDCMP_MOUSEBUTTONS)
                    clics++;
                else if (m->Class == IDCMP_MOUSEMOVE)
                    movidos++;
                ReplyMsg((struct Message *)m);
            }
        }
        CloseWindow(w);
    } else {
        PutStr((CONST_STRPTR)"manejador: sin ventana\n");
    }
    io->io_Command = IND_REMHANDLER;
    io->io_Data = &h;
    DoIO((struct IORequest *)io);
    escribe("manejador: IND_REMHANDLER, error %ld\n", io->io_Error, 0, 0, 0);
    CloseDevice((struct IORequest *)io);
    DeleteIORequest((struct IORequest *)io);
    DeleteMsgPort(puerto);
    escribe("manejador: vio %ld botones, %ld movimientos y %ld teclas; is_Data bien %ld\n", botones, movimientos > 0,
            teclas, datos_bien > 0);
    for (LONG k = 0; k < vistos; k++)
        if (visto[k].clase == IECLASS_RAWMOUSE && (visto[k].codigo & ~IECODE_UP_PREFIX) == IECODE_LBUTTON)
            escribe("manejador: botón izquierdo, código %lx, calificador %lx\n", visto[k].codigo, visto[k].calif, 0, 0);
    escribe("ventana: %ld IDCMP_MOUSEBUTTONS (el manejador se los comió), IDCMP_MOUSEMOVE %ld\n", clics, movidos > 0, 0,
            0);
    return 0;
}
