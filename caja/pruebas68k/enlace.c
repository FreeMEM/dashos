/*
    La caja Amiga: MakeLink de dos.library (enlaces duros y blandos), y lo que dicen Examine y Lock de ellos. Es una
    prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py
    de Dash). En RAM:. Sin ExNext: el Amiga da el enlace duro como tipo -4 y el original como -3, y en Linux los dos
    nombres son el mismo fichero (no se sabe cuál es el enlace). Sin enlaces de un cajón: el RAM: de 3.1 los hace (aun
    dentro de sí mismo) y Linux no.
*/
#include <exec/types.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <dos/dosextens.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

static void escribe(const char *f, LONG a, LONG b, LONG c)
{
    LONG v[3] = { a, b, c };
    VPrintf((CONST_STRPTR)f, v);
}

static struct FileInfoBlock *fib;

static void mira(const char *n)
{
    BPTR l = Lock((CONST_STRPTR)n, SHARED_LOCK);
    if (!l) {
        escribe("%s: Lock 0, IoErr %ld\n", (LONG)n, IoErr(), 0);
        return;
    }
    if (Examine(l, fib))
        escribe("%s: tipo %ld, largo %ld\n", (LONG)n, fib->fib_DirEntryType, fib->fib_Size);
    UnLock(l);
}

static void lee(const char *n)
{
    BPTR f = Open((CONST_STRPTR)n, MODE_OLDFILE);
    char b[16];
    LONG k = f ? Read(f, b, 15) : -1;
    if (f)
        Close(f);
    if (k < 0)
        k = 0;
    b[k] = 0;
    escribe("%s se lee: %ld bytes [%s]\n", (LONG)n, k, (LONG)b);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    fib = AllocDosObject(DOS_FIB, NULL);
    BPTR d = CreateDir((CONST_STRPTR) "RAM:enlaces");
    UnLock(d);
    BPTR f = Open((CONST_STRPTR) "RAM:enlaces/original", MODE_NEWFILE);
    Write(f, (APTR) "hola enlace", 11);
    Close(f);
    BPTR o = Lock((CONST_STRPTR) "RAM:enlaces/original", SHARED_LOCK);
    LONG r = MakeLink((CONST_STRPTR) "RAM:enlaces/duro", o, LINK_HARD);
    escribe("MakeLink duro: %ld, IoErr %ld\n", r != 0, r ? 0 : IoErr(), 0);
    UnLock(o);
    r = MakeLink((CONST_STRPTR) "RAM:enlaces/blando", (LONG) "original", LINK_SOFT);
    escribe("MakeLink blando: %ld, IoErr %ld\n", r != 0, r ? 0 : IoErr(), 0);
    o = Lock((CONST_STRPTR) "RAM:enlaces/original", SHARED_LOCK);
    r = MakeLink((CONST_STRPTR) "RAM:enlaces/duro", o, LINK_HARD);
    escribe("MakeLink duro sobre uno que ya esta: %ld, IoErr %ld\n", r != 0, r ? 0 : IoErr(), 0);
    UnLock(o);
    mira("RAM:enlaces/original");
    mira("RAM:enlaces/duro");
    mira("RAM:enlaces/blando");
    lee("RAM:enlaces/duro");
    lee("RAM:enlaces/blando");
    r = DeleteFile((CONST_STRPTR) "RAM:enlaces/original");
    escribe("borrar el original: %ld\n", r != 0, 0, 0);
    lee("RAM:enlaces/duro");
    mira("RAM:enlaces/blando");
    DeleteFile((CONST_STRPTR) "RAM:enlaces/duro");
    DeleteFile((CONST_STRPTR) "RAM:enlaces/blando");
    DeleteFile((CONST_STRPTR) "RAM:enlaces");
    FreeDosObject(DOS_FIB, fib);
    return 0;
}
