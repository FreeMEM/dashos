/*
    Lo que un 68040 deja al software: FINTRZ, FINT, FMOVECR, FSIN, FETOX, FMOD, FGETEXP... En un Amiga con 68040 las
    resuelve 68040.library; en uno con 68020 y 68882, la FPU. Las usan los programas compilados para 68020 con 68881
    (Tachyon, Titán Kaizark), y en la caja de PC, que va como un 68040, tienen que dar lo mismo. Es una prueba del
    oráculo (FS-UAE con el Kickstart; tools/emu_run.py de Dash con --set fpu=68882). Los resultados que no son exactos, redondeados a
    millonésimas: el último bit de una transcendente cambia de una FPU a otra. (Falta FINT de 2.5: el FS-UAE da 3, y el
    manual del 68881 dice 2, el par, que es lo que da la caja.)
*/
#include <exec/types.h>
#include <exec/execbase.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

/* `bien`: lo que da el 68882 (el programa acaba con 10 si algo no sale). */
static LONG fallos;
static void di(const char *que, LONG v, LONG bien)
{
    if (v != bien) fallos++;
    LONG a[2] = { (LONG)que, v };
    VPrintf((CONST_STRPTR)"%s: %ld\n", a);
}

#define UNO(nombre, orden)                                                                \
    static LONG nombre(double x, double por)                                              \
    {                                                                                     \
        LONG r;                                                                           \
        __asm__ volatile("fmove.d %1,fp0\n" orden " fp0,fp0\n" "fmul.d %2,fp0\n"          \
                         "fmove.l fp0,%0" : "=d"(r) : "m"(x), "m"(por) : "fp0");          \
        return r;                                                                         \
    }
UNO(fintrz, "fintrz.x")
UNO(fint, "fint.x")
UNO(fsin, "fsin.x")
UNO(fcos, "fcos.x")
UNO(ftan, "ftan.x")
UNO(fatan, "fatan.x")
UNO(fetox, "fetox.x")
UNO(flogn, "flogn.x")
UNO(flog10, "flog10.x")
UNO(ftwotox, "ftwotox.x")
UNO(fgetexp, "fgetexp.x")
UNO(fgetman, "fgetman.x")

#define DOS(nombre, orden)                                                                \
    static LONG nombre(double x, double y, double por)                                    \
    {                                                                                     \
        LONG r;                                                                           \
        __asm__ volatile("fmove.d %1,fp0\n" orden " %2,fp0\n" "fmul.d %3,fp0\n"           \
                         "fmove.l fp0,%0" : "=d"(r) : "m"(x), "m"(y), "m"(por) : "fp0");  \
        return r;                                                                         \
    }
DOS(fmod, "fmod.d")
DOS(frem, "frem.d")
DOS(fscale, "fscale.d")

#define CONSTANTE(n, por)                                                                 \
    ({ LONG r; double p = por;                                                            \
       __asm__ volatile("fmovecr.x #" #n ",fp0\nfmul.d %1,fp0\nfmove.l fp0,%0"            \
                        : "=d"(r) : "m"(p) : "fp0"); r; })

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 36);
    if (!DOSBase) return 20;
    if (!(SysBase->AttnFlags & (AFF_68881 | AFF_68882 | AFF_FPU40))) {
        PutStr((CONST_STRPTR)"sin FPU\n");
        return 5;
    }
    di("FINTRZ 2.75", fintrz(2.75, 1), 2);
    di("FINTRZ -2.75", fintrz(-2.75, 1), -2);
    di("FINT 2.6", fint(2.6, 1), 3);
    di("FINT 3.5", fint(3.5, 1), 4);
    di("FMOVECR pi", CONSTANTE(0x00, 1000000.0), 3141593);
    di("FMOVECR e", CONSTANTE(0x0C, 1000000.0), 2718282);
    di("FMOVECR 0", CONSTANTE(0x0F, 1000000.0), 0);
    di("FMOVECR ln 2", CONSTANTE(0x30, 1000000.0), 693147);
    di("FMOVECR 1", CONSTANTE(0x32, 1000000.0), 1000000);
    di("FMOVECR 10^4", CONSTANTE(0x35, 1.0), 10000);
    di("FSIN 1", fsin(1, 1000000.0), 841471);
    di("FCOS 1", fcos(1, 1000000.0), 540302);
    di("FTAN 1", ftan(1, 1000000.0), 1557408);
    di("FATAN 1", fatan(1, 1000000.0), 785398);
    di("FETOX 1", fetox(1, 1000000.0), 2718282);
    di("FLOGN 10", flogn(10, 1000000.0), 2302585);
    di("FLOG10 1000", flog10(1000, 1000000.0), 3000000);
    di("FTWOTOX 0.5", ftwotox(0.5, 1000000.0), 1414214);
    di("FGETEXP 40", fgetexp(40, 1), 5);
    di("FGETMAN 40", fgetman(40, 1000000.0), 1250000);
    di("FMOD 17, 5", fmod(17, 5, 1), 2);
    di("FREM 18, 5", frem(18, 5, 1), -2);
    di("FSCALE 3, 4", fscale(3, 4, 1), 48);
    CloseLibrary((struct Library *)DOSBase);
    return fallos ? 10 : 0;
}
