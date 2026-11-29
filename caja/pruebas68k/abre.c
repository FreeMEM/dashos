/*
    La caja Amiga: abre la biblioteca que se le diga (OpenLibrary del primer argumento, versión 0) y dice si abrió, su
    versión y su revisión. Para cazar huecos con bibliotecas de disco de otros AmigaOS (CAJA_AMIGAOS).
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
    static char nombre[128];
    STRPTR a = GetArgStr();
    LONG n = 0;
    while (a && a[n] && a[n] != '\n' && a[n] != ' ' && n < 127) {
        nombre[n] = a[n];
        n++;
    }
    nombre[n] = 0;
    struct Library *l = OpenLibrary((CONST_STRPTR)nombre, 0);
    LONG v[3] = { (LONG)nombre, l ? l->lib_Version : 0, l ? l->lib_Revision : 0 };
    VPrintf((CONST_STRPTR)(l ? "%s: abre, %ld.%ld\n" : "%s: no abre\n"), v);
    if (l)
        CloseLibrary(l);
    return l ? 0 : 10;
}
