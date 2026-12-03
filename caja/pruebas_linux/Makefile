# La caja Amiga en Linux (docs/CAJA_LINUX_LOOP.md): los programas 68k de sus pruebas (prueba.sh), ejecutables hunk
# de AmigaOS. Hace falta la cadena del Amiga de Dash (/opt/amiga). Los .exe van en git: las pruebas no dependen de ella.
A := /opt/amiga/bin/m68k-amigaos-
CFLAGS_68K := -m68020 -O2 -ffreestanding -fno-builtin -nostdlib -nostartfiles -fomit-frame-pointer -Wall
LIBGCC = -L$(dir $(shell $(A)gcc -m68020 -print-libgcc-file-name)) -lgcc

all: cajones.exe consola.exe tipo.exe teclas.exe maquina.bin ventana.bin disco.bin

%.exe: entrada.s %.c
	$(A)as -m68020 --register-prefix-optional entrada.s -o entrada.o
	$(A)gcc $(CFLAGS_68K) entrada.o $*.c -o $@ $(LIBGCC)
	rm -f entrada.o

# M1 (docs/CHIPS_LOOP.md): la ROM de prueba de la máquina entera (maquina.sh), un binario plano en $F80000. Va en git.
maquina.bin: maquina.s
	$(A)as -m68000 --register-prefix-optional maquina.s -o maquina.o
	$(A)ld maquina.o -o maquina.exe
	python3 ../../jit-host/pruebas68k/hunk2bin.py maquina.exe $@ 0xF80000
	rm -f maquina.o maquina.exe

# M2: la ROM de prueba de la ventana vertical (ventana.s), igual que maquina.bin. Va en git.
ventana.bin: ventana.s
	$(A)as -m68000 --register-prefix-optional ventana.s -o ventana.o
	$(A)ld ventana.o -o ventana.exe
	python3 ../../jit-host/pruebas68k/hunk2bin.py ventana.exe $@ 0xF80000
	rm -f ventana.o ventana.exe

# N1: el código del bloque de arranque del ADF propio (disco.s), en un binario plano sin reubicaciones (desde el byte 12
# del bloque); tools/adf_propio.py hace el ADF con él. Va en git.
disco.bin: disco.s
	$(A)as -m68000 --register-prefix-optional disco.s -o disco.o
	$(A)ld disco.o -o disco.exe
	python3 ../../jit-host/pruebas68k/hunk2bin.py disco.exe $@ 0
	rm -f disco.o disco.exe
