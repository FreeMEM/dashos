/*
    DashOS, M1 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux. Un A500 desnudo (512 KB de chip
    RAM, OCS, PAL, sin ampliaciones, DF0 sin disco) que arranca una ROM de Kickstart con los chips de caja/chips, sin
    nada de la caja nativa: ni exec propio, ni línea A, ni las bibliotecas de la caja, ni Enforcer. En x86, con el
    68000 de RelevoJIT (maquina.c); M4, en ARM, con el 68040 de Emu68 (maquina_emu68.c). Lo común, en
    maquina_comun.c.

    caja-amiga [-v] --maquina [<rom> [--ext <rom>]] [--chip 512|1024] [--slow 0|512] [--segundos N] [--interprete]
               [--captura N fichero.png]... [--capturas N1,N2,... prefijo] [--volcado fichero] [--serie fichero]
               [--huellas N1,N2,...] [--pares L:C...] [--espera-disco] [--ventana] [--df0 fichero.adf]

    M2: --captura guarda la imagen de Denise (752 x 286) del cuadro N (1 es el primero acabado) como PNG, y escribe su
    huella (FNV-1a de 64 bits de los bytes R, G, B); --capturas, varias, en <prefijo>N.png. --volcado escribe la chip
    RAM al acabar (para mirar; lo que hay lo ha escrito la ROM: fuera de git).

    M3: --ext da la ROM de extensión (512 KB, en $E00000), como la de AROS; vale también una ROM de 1 MB con las dos
    (la extensión primero). Sin ROM, la de AROS de la caché de tools/rom_aros.sh. --serie guarda lo que sale por el
    puerto serie (AROS escribe ahí su registro); CAJA_AMIGA_TRAZA=serie lo saca por la traza.

    M4b (la caja de DashOS, en arranque-virt): --huellas da la huella de esos cuadros sin guardarlos (DashOS no tiene
    ficheros para la caja); --pares, las huellas que se esperan de una pantalla entrelazada, de dos en dos (campo largo y
    campo corto, las de FS-UAE de maquina.sh), y al acabar se dice cuántos pares de cuadros seguidos son de esos;
    --espera-disco dice al acabar si llegó a la hora pedida sin caer y con DF0 sondeada por lo menos dos veces desde los
    4 s (la espera del disco), y con --pares, si un tercio de los pares es de los esperados. CAJA_AMIGA_TRAZA=serie o
    df0, sin "maquina", saca solo esas líneas de la traza (lo que sale por el puerto serie, lo que hace DF0).

    M5: --ventana pone la imagen en una ventana del compositor (pegamento/src/maquina_ventana.rs): 752 x 572, con las
    líneas dobladas o, con entrelazado, los dos campos tejidos; a 50 cuadros por segundo de hora del Amiga, durmiendo si
    va por delante de la hora real. Al acabar, se queda con el último cuadro hasta que se cierre, y dice sus huellas (con
    --pares, si son las de FS-UAE). En DashOS va sola si `inicio` le da el canal "ventanas"; en Linux, al compositor de
    la sesión ($WAYLAND_DISPLAY).

    N1 (fase 3): --df0 mete en DF0 un disco de un ADF (880 KB, un disco DD), protegido contra escritura: la unidad lo
    da en MFM al controlador de disco de Paula, que lo lee por DMA (caja/chips: disquetera.rs, mfm.rs y disco.rs). Con
    CAJA_AMIGA_TRAZA=df0, cada DMA del disco acabado.

    Con CAJA_AMIGA_TRAZA=maquina, la traza por la salida de errores (maquina.c); con "blit", cada blit del 68k con sus
    registros; con "custom", cada escritura del 68k en los registros de los chips (menos el Blitter, INTENA e INTREQ).
*/
#ifndef DASHOS_MAQUINA_H
#define DASHOS_MAQUINA_H

#include <stdint.h>

/* La máquina entera: argv[0] es "--maquina". Devuelve el código de salida de la caja. */
int maquina_main(int argc, char **argv);

#if defined(__aarch64__)
/* M4: lo que la máquina entera de ARM (maquina_emu68.c) pide a motor_emu68.c. motor_maquina: los ganchos de MainLoop
   (el plazo de los chips, o el 68k ejecutó STOP o RESET; el PC antes de traducir). motor_arrancar_maquina: el 68k desde
   el encendido, en supervisor, hasta que la máquina pone el PC a 0. motor_en_codigo: 1 si `pc` es del código
   traducido (de ejecutar). */
void motor_maquina(void (*plazo)(void), int (*pc_valido)(uint32_t), uint32_t (*pc_perdido)(uint32_t));
void motor_arrancar_maquina(uint32_t pc, uint32_t ssp);
int motor_en_codigo(uint64_t pc);
/* Lo que mira y cambia del 68k: el nivel de los chips (INTF.IPL, también desde un trampolín); si ejecutó STOP o RESET
   (y lo borra); el PC a 0 (acaba); los registros D0-D7, A0-A7, PC, SR, USP, ISP y CACR. */
void motor_maquina_nivel(unsigned n);
int motor_maquina_stop(void);
int motor_maquina_reset(void);
void motor_maquina_acabar(void);
void motor_maquina_regs(uint32_t r[21]);
#endif

#endif
