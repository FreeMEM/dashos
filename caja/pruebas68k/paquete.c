/*
    La caja Amiga: DoPkt de dos.library al puerto de un volumen (lo que da DeviceProc), con las acciones de paquete más
    usadas. Es una prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart;
    tools/emu_run.py de Dash). En RAM:. Los nombres van en BSTR; los cerrojos y las FileInfoBlock, en BPTR.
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

/* Un BSTR en memoria alineada: su BPTR. */
static BPTR bstr(UBYTE *sitio, const char *s)
{
    LONG n = 0;
    while (s[n])
        n++;
    sitio[0] = n;
    for (LONG i = 0; i < n; i++)
        sitio[1 + i] = s[i];
    return MKBADDR(sitio);
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    UBYTE *b1 = AllocMem(256, MEMF_PUBLIC | MEMF_CLEAR), *b2 = AllocMem(256, MEMF_PUBLIC | MEMF_CLEAR);
    struct FileInfoBlock *fib = AllocDosObject(DOS_FIB, NULL);
    BPTR f = Open((CONST_STRPTR) "RAM:paquete.txt", MODE_NEWFILE);
    Write(f, (APTR) "doce bytes!\n", 12);
    Close(f);
    struct MsgPort *p = DeviceProc((CONST_STRPTR) "RAM:");
    escribe("DeviceProc(RAM:): %s\n", (LONG)(p ? "un puerto" : "nada"), 0, 0);
    BPTR ram = Lock((CONST_STRPTR) "RAM:", SHARED_LOCK);

    LONG r = DoPkt(p, ACTION_IS_FILESYSTEM, 0, 0, 0, 0, 0);
    escribe("IS_FILESYSTEM: %ld, IoErr %ld\n", r, IoErr(), 0);
    r = DoPkt(p, ACTION_FLUSH, 0, 0, 0, 0, 0);
    escribe("FLUSH: %ld\n", r, 0, 0);

    BPTR l = DoPkt(p, ACTION_LOCATE_OBJECT, ram, bstr(b1, "paquete.txt"), SHARED_LOCK, 0, 0);
    escribe("LOCATE_OBJECT paquete.txt: %s, IoErr %ld\n", (LONG)(l ? "un cerrojo" : "nada"), l ? 0 : IoErr(), 0);
    if (l) {
        r = DoPkt(p, ACTION_EXAMINE_OBJECT, l, MKBADDR(fib), 0, 0, 0);
        escribe("EXAMINE_OBJECT: %ld; %s, %ld bytes", r, (LONG)fib->fib_FileName, fib->fib_Size);
        escribe(", tipo %ld\n", fib->fib_DirEntryType, 0, 0);
        BPTR c = DoPkt(p, ACTION_COPY_DIR, l, 0, 0, 0, 0);
        escribe("COPY_DIR: %s; SAME_LOCK: %ld\n", (LONG)(c ? "otro cerrojo" : "nada"), SameLock(c, l), 0);
        BPTR padre = DoPkt(p, ACTION_PARENT, l, 0, 0, 0, 0);
        escribe("PARENT: %s; es RAM: %ld\n", (LONG)(padre ? "un cerrojo" : "nada"), SameLock(padre, ram) == LOCK_SAME, 0);
        r = DoPkt(p, ACTION_FREE_LOCK, c, 0, 0, 0, 0);
        escribe("FREE_LOCK de la copia: %ld\n", r, 0, 0);
        DoPkt(p, ACTION_FREE_LOCK, padre, 0, 0, 0, 0);
        DoPkt(p, ACTION_FREE_LOCK, l, 0, 0, 0, 0);
    }
    l = DoPkt(p, ACTION_LOCATE_OBJECT, ram, bstr(b1, "no-existe"), SHARED_LOCK, 0, 0);
    escribe("LOCATE_OBJECT no-existe: %ld, IoErr %ld\n", l != 0, IoErr(), 0);

    r = DoPkt(p, ACTION_SET_COMMENT, 0, ram, bstr(b1, "paquete.txt"), bstr(b2, "por paquete"), 0);
    escribe("SET_COMMENT: %ld\n", r, 0, 0);
    r = DoPkt(p, ACTION_SET_PROTECT, 0, ram, bstr(b1, "paquete.txt"), FIBF_ARCHIVE, 0);
    escribe("SET_PROTECT: %ld\n", r, 0, 0);
    l = Lock((CONST_STRPTR) "RAM:paquete.txt", SHARED_LOCK);
    if (l && Examine(l, fib))
        escribe("Examine: comentario [%s], proteccion $%lx\n", (LONG)fib->fib_Comment, fib->fib_Protection, 0);
    UnLock(l);

    BPTR d = DoPkt(p, ACTION_CREATE_DIR, ram, bstr(b1, "paquete-cajon"), 0, 0, 0);
    escribe("CREATE_DIR: %s\n", (LONG)(d ? "un cerrojo" : "nada"), 0, 0);
    if (d)
        DoPkt(p, ACTION_FREE_LOCK, d, 0, 0, 0, 0);
    r = DoPkt(p, ACTION_DELETE_OBJECT, ram, bstr(b1, "paquete-cajon"), 0, 0, 0);
    escribe("DELETE_OBJECT del cajon: %ld\n", r, 0, 0);
    r = DoPkt(p, ACTION_DELETE_OBJECT, ram, bstr(b1, "paquete-cajon"), 0, 0, 0);
    escribe("DELETE_OBJECT otra vez: %ld, IoErr %ld\n", r, IoErr(), 0);
    r = DoPkt(p, 9999, 0, 0, 0, 0, 0);
    escribe("una accion que no hay: %ld, IoErr %ld\n", r, IoErr(), 0);
    UnLock(ram);
    DeleteFile((CONST_STRPTR) "RAM:paquete.txt");
    FreeDosObject(DOS_FIB, fib);
    FreeMem(b1, 256);
    FreeMem(b2, 256);
    return 0;
}
