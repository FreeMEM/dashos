/*
    La caja Amiga en Linux: el sonido. Toca un segundo de un tono de 440 Hz (una onda triangular, mono de 16 bits a
    48 kHz) con CMD_WRITE de ahi.device y espera a que acabe. Sale por el servidor de sonido del escritorio
    (pegamento/src/linux/sonido.rs). Sin cabeceras de AHI en el compilador: la AHIRequest, a mano (su forma pública).
*/
#include <exec/types.h>
#include <exec/io.h>
#include <exec/memory.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;

struct AHIRequest {
    struct IOStdReq ahir_Std;
    UWORD ahir_Version;
    UWORD ahir_Pad1;
    ULONG ahir_Private[2];
    ULONG ahir_Type;
    ULONG ahir_Frequency;
    LONG ahir_Volume;
    LONG ahir_Position;
    struct AHIRequest *ahir_Link;
};

#define AHIST_M16S 1
#define FREC 48000
#define N FREC

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 37);
    if (!DOSBase)
        return 20;
    struct MsgPort *p = CreateMsgPort();
    struct AHIRequest *r = (struct AHIRequest *)CreateIORequest(p, sizeof(struct AHIRequest));
    WORD *m = AllocMem(N * 2, MEMF_PUBLIC);
    if (!p || !r || !m)
        return 20;
    /* Triangular de 440 Hz: sube y baja en FREC/440 muestras. */
    LONG periodo = FREC / 440;
    for (LONG i = 0; i < N; i++) {
        LONG f = i % periodo;
        LONG v = f < periodo / 2 ? (f * 4 * 8000) / periodo - 8000 : 8000 - ((f - periodo / 2) * 4 * 8000) / periodo;
        m[i] = (WORD)v;
    }
    r->ahir_Version = 4;
    if (OpenDevice((CONST_STRPTR) "ahi.device", 0, (struct IORequest *)r, 0)) {
        PutStr((CONST_STRPTR) "tono: ahi.device no abre\n");
        return 10;
    }
    r->ahir_Std.io_Command = CMD_WRITE;
    r->ahir_Std.io_Data = m;
    r->ahir_Std.io_Length = N * 2;
    r->ahir_Std.io_Offset = 0;
    r->ahir_Type = AHIST_M16S;
    r->ahir_Frequency = FREC;
    r->ahir_Volume = 0x10000;
    r->ahir_Position = 0x8000;
    r->ahir_Link = NULL;
    LONG e = DoIO((struct IORequest *)r);
    LONG v[1] = { e };
    VPrintf((CONST_STRPTR) "tono: CMD_WRITE de 1 s: %ld\n", v);
    CloseDevice((struct IORequest *)r);
    DeleteIORequest((struct IORequest *)r);
    DeleteMsgPort(p);
    FreeMem(m, N * 2);
    return 0;
}
