/*
    La caja Amiga en Linux: el arranque, como la Startup-Sequence. Lo ejecuta la caja antes del programa (salvo con
    CAJA_AMIGA_SIN_ARRANQUE=1): si está SYS:S/Caja-Startup, lo pasa por Execute, línea a línea, con la salida de la
    caja. Si no está, no hace nada. Va dentro de la caja como bytes (caja/arranque_hunk.h, de arranque.exe).
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    BPTR g = Open((CONST_STRPTR) "SYS:S/Caja-Startup", MODE_OLDFILE);
    if (g) {
        Execute((CONST_STRPTR) "", g, Output());
        Close(g);
    }
    CloseLibrary((struct Library *)DOSBase);
    return 0;
}
