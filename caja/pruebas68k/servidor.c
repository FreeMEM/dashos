/*
    El servidor de la caja Amiga en la imagen de usar (docs/CAJA_LINUX_X86_LOOP.md, A1 y A2): lo que hace el Workbench
    de un Amiga con los programas del usuario. La caja de uso (caja.c, CAJA_USO) lo ejecuta tras arrancar y no acaba
    nunca: mientras viva, sus programas siguen (en la caja, las tareas de un programa mueren con él).

    - No lanza nada solo (decisión del usuario del 2026-12-01: los programas se abren a mano, desde el dock o el
      explorador). Cada 200 ms mira su variable local "DashOS-lanzar": la pone la caja (pegamento/src/lanzar.rs) cuando
      DashOS pide un programa (el dock o el explorador, por `sesiones`). La borra y lanza lo que diga: su ruta de dos
      y, detrás, sus argumentos.

    Un programa con icono de herramienta y sin argumentos se lanza como el Workbench desde su icono (lanza_wb.h: sin
    CLI, con un WBStartup), y así lee sus tooltypes (ProTracker 4.1, RTG=WINDOW; lo contó el usuario). Si no, en su
    proceso con su CLI y sus argumentos (LoadSeg y CreateNewProc). Con su cajón como cajón actual y PROGDIR:. Lo que
    hace lo dice por la consola de la caja.

    Lo que lanza un programa del lanzador (pruebas68k/lanzador.c) es lo mismo; este no lee guiones.
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <exec/tasks.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <dos/dostags.h>
#include <dos/var.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include "lanza_wb.h"

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

#define MAX_LINEA 512
#define VARIABLE "DashOS-lanzar"

static void di(const char *f, LONG a, LONG b)
{
    LONG v[2] = { a, b };
    VPrintf((CONST_STRPTR)"  [caja-amiga] servidor: ", 0);
    VPrintf((CONST_STRPTR)f, v);
}

static int es_blanco(char c) { return c == ' ' || c == '\t'; }

/* Corta la primera palabra de *p (con comillas dobles, como el Shell) y deja *p tras ella. */
static char *palabra(char **p)
{
    char *s = *p;
    while (es_blanco(*s)) s++;
    if (!*s) { *p = s; return 0; }
    char *ini;
    if (*s == '"') {
        ini = ++s;
        while (*s && *s != '"') s++;
    } else {
        ini = s;
        while (*s && !es_blanco(*s)) s++;
    }
    if (*s) *s++ = 0;
    *p = s;
    return ini;
}

static struct MsgPort *respuestas_wb;

/* Lanza la línea `lin` (ruta y argumentos) en su proceso, sin esperar. */
static void lanzar(char *lin)
{
    char *q = lin;
    char *prog = palabra(&q);
    if (!prog || prog[0] == '#') return;
    {
        char *r = q;
        while (es_blanco(*r)) r++;
        if (!*r && respuestas_wb && lanzar_wb(prog, respuestas_wb, 65536)) {
            di("abre %s (como el Workbench)\n", (LONG)prog, 0);
            return;
        }
    }
    BPTR seg = LoadSeg((CONST_STRPTR)prog);
    if (!seg) { di("%s no carga (IoErr %ld)\n", (LONG)prog, IoErr()); return; }
    /* Sus argumentos, con el salto de línea del final (como los da el Shell); los suelta dos al acabar el proceso. */
    char *a = AllocVec(MAX_LINEA + 2, MEMF_CLEAR);
    int l = 0;
    while (es_blanco(*q)) q++;
    while (a && q[l] && l < MAX_LINEA) { a[l] = q[l]; l++; }
    if (a) a[l] = '\n';
    /* Su cajón: el del programa, como cajón actual y como PROGDIR:. */
    BPTR dir = 0, casa = 0;
    BPTR f = Lock((CONST_STRPTR)prog, SHARED_LOCK);
    if (f) {
        dir = ParentDir(f);
        casa = dir ? DupLock(dir) : 0;
        UnLock(f);
    }
    const char *corto = (const char *)FilePart((CONST_STRPTR)prog);
    struct Process *p = CreateNewProcTags(NP_Seglist, (ULONG)seg, NP_FreeSeglist, TRUE, NP_Name, (ULONG)corto,
                                          NP_CommandName, (ULONG)prog, NP_Arguments, (ULONG)(a ? a : "\n"),
                                          NP_Cli, TRUE, NP_StackSize, 65536, NP_CurrentDir, (ULONG)dir,
                                          NP_HomeDir, (ULONG)casa,
                                          NP_Input, (ULONG)Open((CONST_STRPTR)"NIL:", MODE_OLDFILE),
                                          NP_CloseInput, TRUE, NP_Output, (ULONG)Output(), NP_CloseOutput, FALSE,
                                          TAG_DONE);
    if (!p) {
        di("%s: CreateNewProc da 0 (IoErr %ld)\n", (LONG)prog, IoErr());
        UnLoadSeg(seg);
        if (dir) UnLock(dir);
        if (casa) UnLock(casa);
        return;
    }
    di("lanza %s\n", (LONG)prog, 0);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase) return 20;
    static char linea[MAX_LINEA + 1];
    respuestas_wb = CreateMsgPort();
    di("listo: espera lo que pida DashOS\n", 0, 0);
    /* Lo que pide DashOS, para siempre. */
    for (;;) {
        Delay(10);
        if (respuestas_wb && recoger_wb(respuestas_wb))
            di("servidor: suelta lo de un programa cerrado a la fuerza (su código y su cajón)\n", 0, 0);
        LONG n = GetVar((CONST_STRPTR)VARIABLE, (STRPTR)linea, MAX_LINEA, GVF_LOCAL_ONLY);
        if (n > 0) {
            DeleteVar((CONST_STRPTR)VARIABLE, GVF_LOCAL_ONLY);
            lanzar(linea);
        }
        /* Ctrl-C no lo para: sin él, los programas que lanzó acabarían también. */
        SetSignal(0, SIGBREAKF_CTRL_C);
    }
    return 0;
}
