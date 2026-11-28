/*
    La caja Amiga: los comentarios y los bits de protección de los ficheros (SetComment, SetProtection, Examine y
    ExNext de dos.library). En la caja de Linux van en atributos extendidos. Es una prueba del oráculo: la misma salida
    en la caja y en un Amiga de verdad (FS-UAE con el Kickstart; tools/emu_run.py de Dash).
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

static void mira(const char *que)
{
    BPTR l = Lock((CONST_STRPTR) "nota.txt", SHARED_LOCK);
    if (!l) {
        escribe("%s: no hay cerrojo\n", (LONG)que, 0, 0);
        return;
    }
    if (Examine(l, fib))
        escribe("%s: proteccion $%08lx, comentario [%s]\n", (LONG)que, fib->fib_Protection, (LONG)fib->fib_Comment);
    UnLock(l);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    fib = AllocDosObject(DOS_FIB, NULL);
    if (!fib)
        return 20;
    UnLock(CreateDir((CONST_STRPTR) "notas"));
    BPTR viejo = CurrentDir(Lock((CONST_STRPTR) "notas", SHARED_LOCK));
    BPTR f = Open((CONST_STRPTR) "nota.txt", MODE_NEWFILE);
    Write(f, (APTR) "hola\n", 5);
    Close(f);
    mira("recien creado");
    LONG r = SetComment((CONST_STRPTR) "nota.txt", (CONST_STRPTR) "un comentario");
    escribe("SetComment: %ld\n", r != 0, 0, 0);
    mira("con comentario");
    r = SetProtection((CONST_STRPTR) "nota.txt", FIBF_ARCHIVE | FIBF_PURE | FIBF_SCRIPT);
    escribe("SetProtection a, p y s: %ld\n", r != 0, 0, 0);
    mira("con bits");
    r = SetProtection((CONST_STRPTR) "nota.txt", FIBF_DELETE | FIBF_EXECUTE);
    escribe("SetProtection sin d ni e: %ld\n", r != 0, 0, 0);
    mira("sin d ni e");
    SetProtection((CONST_STRPTR) "nota.txt", 0);
    static char largo[82];
    for (int i = 0; i < 79; i++)
        largo[i] = 'x';
    /* 79, lo más que cabe en fib_Comment (con 80 depende del sistema de ficheros). */
    r = SetComment((CONST_STRPTR) "nota.txt", (CONST_STRPTR)largo);
    escribe("SetComment de 79: %ld\n", r != 0, 0, 0);
    r = SetComment((CONST_STRPTR) "nota.txt", (CONST_STRPTR) "otro");
    /* ExNext del cajón: el comentario y la protección de cada uno. */
    BPTR d = Lock((CONST_STRPTR) "", SHARED_LOCK);
    if (d && Examine(d, fib))
        while (ExNext(d, fib))
            escribe("ExNext: %s, $%08lx, [%s]\n", (LONG)fib->fib_FileName, fib->fib_Protection, (LONG)fib->fib_Comment);
    UnLock(d);
    r = SetComment((CONST_STRPTR) "nota.txt", (CONST_STRPTR) "");
    mira("comentario vacio");
    r = SetComment((CONST_STRPTR) "noexiste", (CONST_STRPTR) "x");
    escribe("SetComment de uno que no existe: %ld, IoErr %ld\n", r != 0, r ? 0 : IoErr(), 0);
    DeleteFile((CONST_STRPTR) "nota.txt");
    UnLock(CurrentDir(viejo));
    DeleteFile((CONST_STRPTR) "notas");
    FreeDosObject(DOS_FIB, fib);
    return 0;
}
