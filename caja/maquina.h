/*
    DashOS, M1 (docs/CHIPS_LOOP.md, fase 2): la máquina entera en la caja de Linux x86. Un A500 desnudo (512 KB de
    chip RAM, OCS, PAL, sin ampliaciones, DF0 sin disco) que arranca una ROM de Kickstart con el 68000 de RelevoJIT y
    los chips de caja/chips, sin nada de la caja nativa: ni exec propio, ni línea A, ni las bibliotecas de la caja, ni
    Enforcer.

    caja-amiga [-v] --maquina <rom> [--chip 512|1024] [--slow 0|512] [--segundos N] [--interprete]

    Con CAJA_AMIGA_TRAZA=maquina, la traza por la salida de errores (maquina.c).
*/
#ifndef DASHOS_MAQUINA_H
#define DASHOS_MAQUINA_H

/* La máquina entera: argv[0] es "--maquina". Devuelve el código de salida de la caja. */
int maquina_main(int argc, char **argv);

#endif
