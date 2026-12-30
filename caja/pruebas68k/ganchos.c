/*
    Los ganchos de exec al cambiar de tarea: tc_Switch (con TF_SWITCH, al dejar la CPU) y tc_Launch (con TF_LAUNCH, al
    recibirla). Los programas de Dash 3 con tareas cambian con ellos el montón de cada una, y Trasfondo cuenta la CPU.
    Es una prueba del oráculo: la misma salida en la caja y en un Amiga de verdad (FS-UAE con el Kickstart;
    tools/emu_run.py de Dash).

    Los dos ganchos guardan todos los registros, apuntan lo que ven (el SR, A6, la pila, ThisTask y su estado) y cambian
    `mio`, una variable del programa con un valor por tarea, como el montón de Dash.
*/
#include <exec/types.h>
#include <exec/execbase.h>
#include <exec/memory.h>
#include <exec/tasks.h>
#include <devices/timer.h>
#include <dos/dos.h>
#include <proto/exec.h>
#include <proto/dos.h>
#include <proto/timer.h>

struct ExecBase *SysBase;
struct DosLibrary *DOSBase;
struct Device *TimerBase;

#define TAREAS 4
#define VUELTAS 200

struct Mia {
    struct Task *t;
    ULONG guardado;                 /* su `mio` mientras no corre */
    volatile ULONG deja, coge;      /* veces que se llamó a cada gancho */
    volatile ULONG estados_deja;    /* un bit por tc_State visto en tc_Switch */
};
struct Mia mias[TAREAS];                 /* (no static: lo usa el ensamblador, que el compilador no ve) */
static volatile ULONG mio;          /* el de la tarea en marcha */
static volatile ULONG mezclas;      /* veces que una tarea vio el de otra */

/* Lo que ven los ganchos. */
static volatile ULONG total, sin_super, a6_malo, pila_mala, otra_tarea, orden_malo, coge_sin_run;
static volatile ULONG niveles_coge, reloj_atras;
static struct Mia *volatile dentro; /* la que tiene la CPU, de las nuestras */
static struct EClockVal antes;

/* a: 0, deja la CPU; 1, la coge. */
void __attribute__((used)) apunta(struct Mia *m, ULONG a, ULONG sr, ULONG a6, ULONG sp)
{
    struct ExecBase *eb = *(struct ExecBase **)4;
    total++;
    if (!(sr & 0x2000)) sin_super++;
    if (a) niveles_coge |= 1UL << ((sr >> 8) & 7);   /* (tc_Switch, con el nivel que hubiera) */
    if (a6 != (ULONG)eb) a6_malo++;
    if (sp <= (ULONG)eb->SysStkLower || sp > (ULONG)eb->SysStkUpper) pila_mala++;
    if (eb->ThisTask != m->t) otra_tarea++;
    if (a) {
        if (dentro) orden_malo++;
        if (eb->ThisTask->tc_State != TS_RUN) coge_sin_run++;
        dentro = m;
        m->coge++;
        mio = m->guardado;
    } else {
        if (dentro != m) orden_malo++;
        dentro = 0;
        m->deja++;
        m->estados_deja |= 1UL << eb->ThisTask->tc_State;
        m->guardado = mio;
        mio = 0xDEADBEEF;
    }
    /* Una llamada a una función del sistema que se puede llamar desde una interrupción. */
    struct EClockVal e;
    ReadEClock(&e);
    if (e.ev_hi < antes.ev_hi || (e.ev_hi == antes.ev_hi && e.ev_lo < antes.ev_lo)) reloj_atras++;
    antes = e;
}

/* Un gancho por tarea y por sentido: guarda todos los registros y llama a apunta(). */
#define GANCHO(nombre, n, a)                                                    \
    void nombre(void);                                                          \
    __asm__("       .text\n"                                                    \
            "       .even\n"                                                    \
            "       .globl  _" #nombre "\n"                                     \
            "_" #nombre ":\n"                                                   \
            "       movem.l d0-d7/a0-a6,-(sp)\n"                                \
            "       pea     (sp)\n"                                             \
            "       move.l  a6,-(sp)\n"                                         \
            "       moveq   #0,d0\n"                                            \
            "       move.w  sr,d0\n"                                            \
            "       move.l  d0,-(sp)\n"                                         \
            "       pea     " #a ".w\n"                                         \
            "       pea     _mias+20*" #n "\n"                                  \
            "       jsr     _apunta\n"                                          \
            "       lea     20(sp),sp\n"                                        \
            "       movem.l (sp)+,d0-d7/a0-a6\n"                                \
            "       rts\n")
GANCHO(deja0, 0, 0);
GANCHO(coge0, 0, 1);
GANCHO(deja1, 1, 0);
GANCHO(coge1, 1, 1);
GANCHO(deja2, 2, 0);
GANCHO(coge2, 2, 1);
GANCHO(deja3, 3, 0);
GANCHO(coge3, 3, 1);
/* (La estructura es de 20 bytes: lo mira el compilador.) */
typedef char veinte[sizeof(struct Mia) == 20 ? 1 : -1];

static void (*const dejan[TAREAS])(void) = { deja0, deja1, deja2, deja3 };
static void (*const cogen[TAREAS])(void) = { coge0, coge1, coge2, coge3 };

static struct Task *principal;
static BYTE sig_p, sig_h = -1;
static volatile LONG parar, vueltas, bandera;

static void di(const char *f, LONG a, LONG b)
{
    LONG v[2] = { a, b };
    VPrintf((CONST_STRPTR)f, v);
    Flush(Output());
}

static LONG fallos;
static void mira(const char *que, int bien)
{
    if (!bien) fallos++;
    di("%s: %s\n", (LONG)que, (LONG)(bien ? "si" : "no"));
}

struct ListaTarea {
    struct Node ml_Node;
    UWORD ml_NumEntries;
    struct MemEntry ml_ME[2];
};

/* Como CreateTask de amiga.lib, con los ganchos `n` puestos antes de AddTask (los de `cuales`: TF_SWITCH, TF_LAUNCH o
   los dos) y las banderas a 0: las pone AddTask, según haya dirección o no. */
static struct Task *crear(const char *nombre, LONG pri, void (*entrada)(void), int n, UBYTE cuales)
{
    struct Task *t = AllocMem(sizeof(struct Task), MEMF_PUBLIC | MEMF_CLEAR);
    UBYTE *p = AllocMem(4096, MEMF_CLEAR);
    struct ListaTarea *ml = AllocMem(sizeof(struct ListaTarea), MEMF_PUBLIC | MEMF_CLEAR);
    if (!t || !p || !ml) return 0;
    t->tc_Node.ln_Type = NT_TASK;
    t->tc_Node.ln_Pri = pri;
    t->tc_Node.ln_Name = (char *)nombre;
    t->tc_SPLower = p;
    t->tc_SPUpper = p + 4096;
    t->tc_SPReg = p + 4096;
    ml->ml_NumEntries = 2;
    ml->ml_ME[0].me_Addr = t;
    ml->ml_ME[0].me_Length = sizeof(struct Task);
    ml->ml_ME[1].me_Addr = p;
    ml->ml_ME[1].me_Length = 4096;
    t->tc_MemEntry.lh_Head = (struct Node *)&t->tc_MemEntry.lh_Tail;
    t->tc_MemEntry.lh_Tail = 0;
    t->tc_MemEntry.lh_TailPred = (struct Node *)&t->tc_MemEntry.lh_Head;
    AddHead(&t->tc_MemEntry, (struct Node *)ml);
    if (n) {
        mias[n].t = t;
        mias[n].guardado = n * 1000;
        mias[n].deja = mias[n].coge = mias[n].estados_deja = 0;
        if (cuales & TF_SWITCH) t->tc_Switch = (APTR)dejan[n];
        if (cuales & TF_LAUNCH) t->tc_Launch = (APTR)cogen[n];
    }
    AddTask(t, (APTR)entrada, 0);
    return t;
}

/* La que va a acabar: exec no llama a su tc_Switch, así que la CPU no es de nadie. El Forbid se va con ella. */
static void acaba(void)
{
    Forbid();
    dentro = 0;
}

/* Lo suyo sigue siendo suyo: `mio` va de n*1000 en adelante, y lo sube de uno en uno. */
static void cuida(ULONG n, ULONG *mia)
{
    if (mio != *mia) mezclas++;
    mio = *mia = *mia + 1;
    (void)n;
}

static volatile ULONG coge_al_empezar;
static void hija_ping(void)
{
    ULONG m = 1000;
    coge_al_empezar = mias[1].coge;
    sig_h = AllocSignal(-1);
    Signal(principal, 1UL << sig_p);
    for (int i = 0; i < VUELTAS; i++) {
        Wait(1UL << sig_h);
        cuida(1, &m);
        Signal(principal, 1UL << sig_p);
    }
    acaba();
}

/* Dos que no sueltan la CPU: se la quita el reloj. Con coma flotante a medias. */
static void ocupada(ULONG n)
{
    ULONG m = n * 1000;
    while (!parar) {
        for (volatile int i = 0; i < 50; i++) ;
        cuida(n, &m);
        vueltas++;
    }
    Signal(principal, 1UL << sig_p);
    acaba();
}
static void hija_ocupada2(void) { ocupada(2); }
static void hija_ocupada3(void) { ocupada(3); }

static void hija_breve(void)
{
    bandera = 1;
    if (mias[1].coge) acaba();
}

LONG inicio(void)
{
    SysBase = *(struct ExecBase **)4;
    DOSBase = (struct DosLibrary *)OpenLibrary((CONST_STRPTR)"dos.library", 36);
    if (!DOSBase) return 20;
    struct MsgPort *mp = CreateMsgPort();
    struct timerequest *tr = mp ? CreateIORequest(mp, sizeof(struct timerequest)) : 0;
    if (!tr || OpenDevice((CONST_STRPTR)"timer.device", UNIT_MICROHZ, (struct IORequest *)tr, 0)) return 21;
    TimerBase = tr->tr_node.io_Device;
    ReadEClock(&antes);
    principal = FindTask(0);
    sig_p = AllocSignal(-1);
    ULONG m = 100;
    BYTE pri = principal->tc_Node.ln_Pri;

    /* La del programa, con los suyos desde ahora. */
    Forbid();
    mias[0].t = principal;
    mio = m;
    dentro = &mias[0];
    principal->tc_Switch = (APTR)deja0;
    principal->tc_Launch = (APTR)coge0;
    principal->tc_Flags |= TF_SWITCH | TF_LAUNCH;
    Permit();

    /* 1. Dos tareas que se esperan. */
    crear("ganchos.ping", pri, hija_ping, 1, TF_SWITCH | TF_LAUNCH);
    Wait(1UL << sig_p);
    mira("una tarea nueva coge la CPU con su tc_Launch", coge_al_empezar == 1);
    for (int i = 0; i < VUELTAS; i++) {
        cuida(0, &m);
        Signal(mias[1].t, 1UL << sig_h);
        Wait(1UL << sig_p);
    }
    Delay(2);
    mira("ida y vuelta: cada una ve lo suyo", mezclas == 0);
    mira("ida y vuelta: los dos ganchos, en cada cambio", mias[1].coge >= VUELTAS && mias[0].deja >= VUELTAS);
    di("la que acabo dejo la CPU %ld veces menos de las que la cogio\n", mias[1].coge - mias[1].deja, 0);
    mira("la del programa la coge tantas veces como la deja", mias[0].coge == mias[0].deja);

    /* 2. Dos que no la sueltan, con el turno del reloj. */
    mezclas = 0;
    crear("ganchos.dos", pri, hija_ocupada2, 2, TF_SWITCH | TF_LAUNCH);
    crear("ganchos.tres", pri, hija_ocupada3, 3, TF_SWITCH | TF_LAUNCH);
    Delay(50);
    cuida(0, &m);
    parar = 1;
    Wait(1UL << sig_p);
    Delay(5);
    mira("por turnos: corren", vueltas > 100);
    mira("por turnos: cada una ve lo suyo", mezclas == 0);
    mira("por turnos: varios cambios", mias[2].coge > 2 && mias[3].coge > 2);
    mira("sin esperar, deja la CPU lista (TS_READY)", (mias[2].estados_deja & ~(1UL << TS_READY)) == 0);
    di("estados al dejarla esperando: $%lx\n", mias[1].estados_deja & (1UL << TS_WAIT | 1UL << TS_RUN), 0);

    /* 3. Si no se deja la CPU, no se llama a nadie. */
    Forbid();
    ULONG t0 = total;
    SetSignal(1UL << sig_p, 1UL << sig_p);
    Wait(1UL << sig_p);
    SetSignal(0, 0);
    ULONG t1 = total;
    Permit();
    mira("un Wait con la senal ya puesta no llama a los ganchos", t0 == t1);

    /* La única tarea del programa, dormida: también deja la CPU. */
    ULONG d0 = mias[0].deja;
    Delay(3);
    mira("sola y dormida, tambien la deja", mias[0].deja > d0 && mias[0].coge == mias[0].deja);

    /* 4. AddTask pone las banderas de los ganchos que haya (y quita las de los que no); después mandan ellas. */
    parar = 0;
    for (int k = 0; k < 4; k++) {
        UBYTE cuales = (k & 1 ? TF_SWITCH : 0) | (k & 2 ? TF_LAUNCH : 0);
        Forbid();
        struct Task *t = crear("ganchos.banderas", pri, hija_breve, 1, cuales);
        ULONG f = t->tc_Flags & (TF_SWITCH | TF_LAUNCH);
        t->tc_Flags &= ~(TF_SWITCH | TF_LAUNCH);
        Permit();
        Delay(1);
        di("AddTask con los ganchos $%lx: tc_Flags $%lx\n", cuales, f);
    }
    bandera = 0;
    crear("ganchos.solo", pri + 1, hija_breve, 1, TF_LAUNCH);
    Delay(2);
    mira("sin tc_Switch, solo tc_Launch", bandera == 1 && mias[1].coge > 0 && mias[1].deja == 0);
    bandera = 0;
    Forbid();
    struct Task *t = crear("ganchos.nada", pri + 1, hija_breve, 1, TF_SWITCH | TF_LAUNCH);
    t->tc_Flags &= ~(TF_SWITCH | TF_LAUNCH);
    Permit();
    Delay(2);
    mira("con las banderas quitadas, ninguno", bandera == 1 && mias[1].coge == 0 && mias[1].deja == 0);

    Forbid();
    principal->tc_Flags &= ~(TF_SWITCH | TF_LAUNCH);
    principal->tc_Switch = principal->tc_Launch = 0;
    Permit();
    ULONG fin = total;
    Delay(2);
    mira("quitados los de la del programa, ninguno", fin == total);

    /* 5. Cómo los llama exec. */
    mira("en modo supervisor", sin_super == 0);
    mira("tc_Launch, con las interrupciones cerradas (nivel 7)", niveles_coge == 1UL << 7);
    mira("en la pila del sistema", pila_mala == 0);
    mira("con A6 = ExecBase", a6_malo == 0);
    mira("con ThisTask = la tarea del gancho", otra_tarea == 0);
    mira("tc_Launch con la tarea en marcha (TS_RUN)", coge_sin_run == 0);
    di("fuera de orden: %ld\n", orden_malo, 0);
    mira("ReadEClock desde el gancho va hacia delante", reloj_atras == 0);

    CloseDevice((struct IORequest *)tr);
    DeleteIORequest(tr);
    DeleteMsgPort(mp);
    FreeSignal(sig_p);
    CloseLibrary((struct Library *)DOSBase);
    return fallos ? 10 : 0;
}
