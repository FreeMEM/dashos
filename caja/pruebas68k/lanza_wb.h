/*
    Lanzar un programa como lo hace el Workbench al pulsar su icono: su proceso sin CLI y, en su puerto, un mensaje
    `WBStartup` con su cajón y su nombre. Así el programa lee los tooltypes de su icono (ProTracker 4.1:
    RTG=WINDOW; lo contó el usuario). Lo usan el servidor de la caja de uso y el lanzador de las escenas.

    `lanzar_wb` da el proceso, o 0 si el programa no tiene un icono de herramienta (WBTOOL) o no se puede lanzar:
    entonces se lanza como siempre, con su CLI. Cuando el programa acaba, su `WBStartup` vuelve a `respuesta`:
    `recoger_wb` suelta lo que quedaba (el código, el cerrojo de su cajón y el mensaje). Un programa que la caja cierra a
    la fuerza no lo devuelve: `recoger_wb` lo suelta igual cuando su tarea ya no está (como mucho `MAX_WB` a la vez).

    Necesita SysBase y DOSBase; abre icon.library solo mientras lee el icono.
*/
#ifndef LANZA_WB_H
#define LANZA_WB_H

#include <exec/memory.h>
#include <exec/ports.h>
#include <dos/dostags.h>
#include <workbench/workbench.h>
#include <workbench/startup.h>
#include <proto/icon.h>
#include <exec/execbase.h>

struct Library *IconBase;

/* Los `WBStartup` que aún no han vuelto, con su tarea: para soltar los de los programas cerrados a la fuerza. */
#define MAX_WB 16
static struct WBStartup *wb_fuera[MAX_WB];
static struct Task *wb_tarea[MAX_WB];

/* Si la tarea `t` sigue en exec: la que corre, o en la lista de las listas o de las que esperan. Por su dirección y no
   por su nombre: un programa puede cambiárselo (ProTracker 4.1 se llama "PT4.1 RTG"). Con Forbid puesto. */
static int tarea_viva(struct Task *t)
{
    struct ExecBase *e = SysBase;
    if (e->ThisTask == t) return 1;
    struct List *listas[2] = { &e->TaskReady, &e->TaskWait };
    for (int k = 0; k < 2; k++) {
        int n = 0;
        for (struct Node *x = listas[k]->lh_Head; x && x->ln_Succ && n < 10000; x = x->ln_Succ, n++)
            if ((struct Task *)x == t) return 1;
    }
    return 0;
}

/* La pila que pide su icono, o 0 si no es un icono de herramienta. */
static LONG pila_del_icono(const char *prog)
{
    IconBase = OpenLibrary((CONST_STRPTR)"icon.library", 37);
    if (!IconBase) return 0;
    LONG pila = 0;
    struct DiskObject *d = GetDiskObject((CONST_STRPTR)prog);
    if (d) {
        if (d->do_Type == WBTOOL) pila = d->do_StackSize > 4096 ? d->do_StackSize : 4096;
        FreeDiskObject(d);
    }
    CloseLibrary(IconBase);
    IconBase = 0;
    return pila;
}

static struct Process *lanzar_wb(const char *prog, struct MsgPort *respuesta, LONG pila_min)
{
    LONG pila = pila_del_icono(prog);
    if (!pila) return 0;
    if (pila < pila_min) pila = pila_min;
    BPTR f = Lock((CONST_STRPTR)prog, SHARED_LOCK);
    if (!f) return 0;
    BPTR dir = ParentDir(f);
    UnLock(f);
    if (!dir) return 0;
    const char *corto = (const char *)FilePart((CONST_STRPTR)prog);
    LONG n = 0;
    while (corto[n]) n++;
    struct WBStartup *w = AllocVec(sizeof(struct WBStartup) + sizeof(struct WBArg) + n + 1, MEMF_PUBLIC | MEMF_CLEAR);
    BPTR seg = w ? LoadSeg((CONST_STRPTR)prog) : 0;
    if (!seg) {
        if (w) FreeVec(w);
        UnLock(dir);
        return 0;
    }
    struct WBArg *arg = (struct WBArg *)(w + 1);
    char *nombre = (char *)(arg + 1);
    for (LONG i = 0; i <= n; i++) nombre[i] = corto[i];
    /* PROGDIR: es su cajón; el cajón actual lo pone su arranque con wa_Lock, como con el Workbench. Mientras se
       crea, la orden de nuestro CLI es su ruta: la caja da a sus ventanas ese app_id (el de quien lo crea, porque no
       lleva CLI), y el dock de DashOS las reconoce. */
    static char antes[256];
    BOOL con_nombre = GetProgramName((STRPTR)antes, sizeof antes);
    SetProgramName((CONST_STRPTR)prog);
    struct Process *p = CreateNewProcTags(NP_Seglist, (ULONG)seg, NP_FreeSeglist, FALSE, NP_Name, (ULONG)nombre,
                                          NP_StackSize, pila, NP_HomeDir, (ULONG)DupLock(dir),
                                          NP_CurrentDir, (ULONG)DupLock(dir), TAG_DONE);
    SetProgramName((CONST_STRPTR)(con_nombre ? antes : ""));
    if (!p) {
        UnLoadSeg(seg);
        FreeVec(w);
        UnLock(dir);
        return 0;
    }
    w->sm_Message.mn_Node.ln_Type = NT_MESSAGE;
    w->sm_Message.mn_ReplyPort = respuesta;
    w->sm_Message.mn_Length = sizeof(struct WBStartup);
    w->sm_Process = &p->pr_MsgPort;
    w->sm_Segment = seg;
    w->sm_NumArgs = 1;
    w->sm_ArgList = arg;
    arg->wa_Lock = dir;
    arg->wa_Name = (void *)nombre;
    for (int i = 0; i < MAX_WB; i++)
        if (!wb_fuera[i]) {
            wb_fuera[i] = w;
            wb_tarea[i] = &p->pr_Task;
            break;
        }
    PutMsg(&p->pr_MsgPort, &w->sm_Message);
    return p;
}

static void soltar_wb(struct WBStartup *w)
{
    for (int i = 0; i < MAX_WB; i++)
        if (wb_fuera[i] == w) wb_fuera[i] = 0;
    UnLoadSeg(w->sm_Segment);
    UnLock(w->sm_ArgList[0].wa_Lock);
    FreeVec(w);
}

/* Los `WBStartup` de los programas que acabaron, y los de los que la caja cerró a la fuerza (su tarea ya no está, y no
   lo devolverán). Da cuántos de estos últimos soltó. */
static int recoger_wb(struct MsgPort *respuesta)
{
    struct Message *m;
    while ((m = GetMsg(respuesta))) soltar_wb((struct WBStartup *)m);
    /* Sin que corra nadie, para que ninguno lo devuelva mientras se mira: los que vuelvan ahora, al montón, y los que
       no tienen tarea, también (por su dirección: `tarea_viva`). Se sueltan después (UnLock puede esperar, y eso rompería el Forbid). */
    struct WBStartup *sueltos[MAX_WB * 2];
    int n = 0, forzados = 0;
    Forbid();
    while (n < MAX_WB && (m = GetMsg(respuesta))) sueltos[n++] = (struct WBStartup *)m;
    for (int i = 0; i < MAX_WB; i++) {
        struct WBStartup *w = wb_fuera[i];
        int ya = 0;
        for (int k = 0; k < n; k++) ya |= sueltos[k] == w;
        if (w && !ya && !tarea_viva(wb_tarea[i])) {
            sueltos[n++] = w;
            wb_fuera[i] = 0;
            forzados++;
        }
    }
    Permit();
    for (int k = 0; k < n; k++) soltar_wb(sueltos[k]);
    return forzados;
}

#endif
