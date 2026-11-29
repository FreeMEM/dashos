/*
    DashOS, M1 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux x86. Un A500 desnudo (512 KB de
    chip RAM, OCS, PAL, sin ampliaciones, DF0 sin disco) que arranca una ROM de Kickstart con el 68000 de RelevoJIT y
    los chips de caja/chips, sin nada de la caja nativa: ni exec propio, ni línea A, ni las bibliotecas de la caja, ni
    Enforcer.

    caja-amiga [-v] --maquina [<rom> [--ext <rom>]] [--chip 512|1024] [--slow 0|512] [--segundos N] [--interprete]
               [--captura N fichero.png]... [--capturas N1,N2,... prefijo] [--volcado fichero] [--serie fichero]

    M2: --captura guarda la imagen de Denise (752 x 286) del cuadro N (1 es el primero acabado) como PNG, y escribe su
    huella (FNV-1a de 64 bits de los bytes R, G, B); --capturas, varias, en <prefijo>N.png. --volcado escribe la chip
    RAM al acabar (para mirar; lo que hay lo ha escrito la ROM: fuera de git).

    M3: --ext da la ROM de extensión (512 KB, en $E00000), como la de AROS; vale también una ROM de 1 MB con las dos
    (la extensión primero). Sin ROM, la de AROS de la caché de tools/rom_aros.sh. --serie guarda lo que sale por el
    puerto serie (AROS escribe ahí su registro); CAJA_AMIGA_TRAZA=serie lo saca por la traza.

    Con CAJA_AMIGA_TRAZA=maquina, la traza por la salida de errores (maquina.c); con "blit", cada blit del 68k con sus
    registros; con "custom", cada escritura del 68k en los registros de los chips (menos el Blitter, INTENA e INTREQ).
*/
#ifndef DASHOS_MAQUINA_H
#define DASHOS_MAQUINA_H

/* La máquina entera: argv[0] es "--maquina". Devuelve el código de salida de la caja. */
int maquina_main(int argc, char **argv);

#endif
