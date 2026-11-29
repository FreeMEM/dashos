/*
    La caja Amiga: Execute(orden, entrada, salida) de dos.library con una entrada: tras la orden (que puede ir vacía),
    las órdenes que siguen en la entrada, hasta su final. Es una prueba del oráculo: la misma salida en la caja y en un
    Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash). Necesita eco.exe en el cajón actual (escribe
    sus argumentos; con FALLA acaba con 20).
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

static void escribe(const char *f, LONG a, LONG b)
{
    LONG v[2] = { a, b };
    VPrintf((CONST_STRPTR)f, v);
    Flush(Output());
}

static BPTR guion(const char *nombre, const char *texto)
{
    BPTR f = Open((CONST_STRPTR)nombre, MODE_NEWFILE);
    if (!f)
        return 0;
    LONG n = 0;
    while (texto[n])
        n++;
    Write(f, (APTR)texto, n);
    Close(f);
    return Open((CONST_STRPTR)nombre, MODE_OLDFILE);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    BPTR g = guion("guion1", "eco.exe uno\n; un comentario\n\n   \neco.exe dos \"tres cuatro\"\neco.exe cinco\neco.exe seis ; tras el punto y coma\neco.exe \"siete ; ocho\"\n");
    LONG r = Execute((CONST_STRPTR)"eco.exe cero", g, Output());
    escribe("Execute con orden y guion: %ld\n", r, 0);
    g = guion("guion2", "eco.exe solo\n");
    r = Execute((CONST_STRPTR)"", g, Output());
    escribe("Execute sin orden, con guion: %ld\n", r, 0);
    g = guion("guion3", "eco.exe antes\neco.exe FALLA\neco.exe no llega\n");
    r = Execute((CONST_STRPTR)"", g, Output());
    escribe("Execute con una que falla: %ld\n", r, 0);
    g = guion("guion4", "eco.exe sin salto al final");
    r = Execute((CONST_STRPTR)"", g, Output());
    escribe("Execute sin salto al final: %ld\n", r, 0);
    /* Este lo cierra el programa: Execute no cierra la entrada (los demás quedan abiertos y no se borran). */
    Close(g);
    Delay(50);
    escribe("fin\n", 0, 0);
    /* Lo que sigue abierto no se puede borrar. */
    LONG b1 = DeleteFile((CONST_STRPTR)"guion1") != 0, b2 = DeleteFile((CONST_STRPTR)"guion2") != 0;
    LONG b3 = DeleteFile((CONST_STRPTR)"guion3") != 0, b4 = DeleteFile((CONST_STRPTR)"guion4") != 0;
    escribe("se borran: guion1 %ld, guion2 %ld, ", b1, b2);
    escribe("guion3 %ld, guion4 %ld\n", b3, b4);
    return 0;
}
