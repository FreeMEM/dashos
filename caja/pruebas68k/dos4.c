/*
    La caja Amiga: SetProgramName, SetPrompt y SetCurrentDirName de dos.library (Directory Opus 5 llama a la primera).
    Es una prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart;
    tools/emu_run.py de Dash). Con nombres de varios largos: lo que devuelve, lo que da después su Get, y el IoErr.
    Al acabar deja lo que había.
*/
#include <exec/types.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

static void escribe(const char *f, LONG a, LONG b, LONG c, LONG d)
{
    LONG v[4] = { a, b, c, d };
    VPrintf((CONST_STRPTR)f, v);
}

static int largo(const char *s)
{
    int n = 0;
    while (s[n])
        n++;
    return n;
}

static char nombre[400];
static char leido[400];
static char antes[400];
static char programa[400];

static void prueba(int cual, const char *que, int n)
{
    for (int i = 0; i < n; i++)
        nombre[i] = 'a' + i % 26;
    nombre[n] = 0;
    SetIoErr(0);
    LONG r = cual == 0 ? SetProgramName((STRPTR)nombre) : cual == 1 ? SetPrompt((STRPTR)nombre)
                                                                    : SetCurrentDirName((STRPTR)nombre);
    LONG e = IoErr();
    leido[0] = 0;
    LONG g = cual == 0 ? GetProgramName((STRPTR)leido, sizeof leido) : cual == 1 ? GetPrompt((STRPTR)leido, sizeof leido)
                                                                                : GetCurrentDirName((STRPTR)leido, sizeof leido);
    int igual = largo(leido) == n;
    for (int i = 0; igual && i < n; i++)
        igual = leido[i] == nombre[i];
    escribe("%s(%ld letras): %ld", (LONG)que, n, r, 0);
    escribe(", IoErr %ld; luego da %ld, %ld letras", e, g, largo(leido), 0);
    escribe("%s\n", (LONG)(igual ? ", el nombre puesto" : ""), 0, 0, 0);
}

static const int largos[] = { 0, 5, 50, 78, 79, 80, 100, 103, 104, 105, 150, 250, 254, 255, 256, 300, -1 };

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    static const char *que[] = { "SetProgramName", "SetPrompt", "SetCurrentDirName" };
    for (int cual = 0; cual < 3; cual++) {
        antes[0] = 0;
        if (cual == 0) {
            GetProgramName((STRPTR)antes, sizeof antes);
            GetProgramName((STRPTR)programa, sizeof programa);
        }
        else if (cual == 1)
            GetPrompt((STRPTR)antes, sizeof antes);
        else
            GetCurrentDirName((STRPTR)antes, sizeof antes);
        for (int k = 0; largos[k] >= 0; k++)
            prueba(cual, que[cual], largos[k]);
        if (cual == 0)
            SetProgramName((STRPTR)antes);
        else if (cual == 1)
            SetPrompt((STRPTR)antes);
        else
            SetCurrentDirName((STRPTR)antes);
    }
    /* GetProgramName con un búfer corto. */
    SetProgramName((STRPTR)"programa");
    leido[0] = 'x';
    leido[1] = 0;
    SetIoErr(0);
    LONG g = GetProgramName((STRPTR)leido, 5);
    escribe("GetProgramName en 5 bytes: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetProgramName((STRPTR)programa);
    GetPrompt((STRPTR)antes, sizeof antes);
    SetPrompt((STRPTR)"indicador");
    leido[0] = 'x';
    SetIoErr(0);
    g = GetPrompt((STRPTR)leido, 5);
    escribe("GetPrompt en 5 bytes: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetPrompt((STRPTR)antes);
    GetCurrentDirName((STRPTR)antes, sizeof antes);
    SetCurrentDirName((STRPTR)"cajon");
    leido[0] = 'x';
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, 3);
    escribe("GetCurrentDirName en 3 bytes: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, 0);
    escribe("GetCurrentDirName en 0 bytes: %ld, IoErr %ld\n", g, IoErr(), 0, 0);
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, 6);
    escribe("GetCurrentDirName en 6 bytes (justo): %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, 7);
    escribe("GetCurrentDirName en 7 bytes: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, sizeof leido);
    escribe("GetCurrentDirName en 400 bytes: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetIoErr(0);
    g = GetCurrentDirName((STRPTR)leido, 1);
    escribe("GetCurrentDirName en 1 byte: %ld, IoErr %ld, \"%s\"\n", g, IoErr(), (LONG)leido, 0);
    SetCurrentDirName((STRPTR)antes);
    return 0;
}
