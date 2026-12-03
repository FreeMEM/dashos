/*
    La caja Amiga: un programa que se abre como desde el Workbench (sin CLI) y acaba como debe: recoge su WBStartup
    de su puerto, espera un poco y lo devuelve con Forbid, como hace el arranque de cualquier programa. Para la prueba de
    `lanza_wb.h` (`caja/pruebas_linux/forzar.sh`): quien lo lanzó suelta su código al volverle el mensaje, y no otra vez
    al ver que su tarea ya no está.
*/
#include <exec/types.h>
#include <dos/dosextens.h>
#include <workbench/startup.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    struct Process *yo = (struct Process *)FindTask(0);
    WaitPort(&yo->pr_MsgPort);
    struct Message *wb = GetMsg(&yo->pr_MsgPort);
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (DOSBase) {
        Delay(25);
        CloseLibrary((struct Library *)DOSBase);
    }
    Forbid();
    if (wb) ReplyMsg(wb);
    return 0;
}
