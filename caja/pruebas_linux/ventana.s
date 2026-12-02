| M2 (docs/CHIPS_LOOP.md): una ROM de prueba propia, sin nada del Kickstart, para medir en FS-UAE (A500 de OCS) qué
| hace el biestable vertical de la ventana (DIWSTRT/DIWSTOP) en el borrado vertical y al final del cuadro, y si la
| lectura de planos vuelve a empezar en una línea en la que ya paró. Pone nueve escenas, tres segundos (150 cuadros)
| cada una, y vuelve a empezar; cada una con su lista del Copper en COP1LC (y COP2LC en la I):
|
| A (rojo): al empezar el cuadro, VSTART = 1 y VSTOP = $02 (con el bit 8, $102), sin planos; en la línea $61, un
|   plano, la ventana de $63 a $F4 y el puntero. Como la lista del Kickstart 3.1, sin DIWHIGH.
| B (verde): como A, y además DIWHIGH ($1E4) = 0 al empezar y $2000 en la línea $61 (lo que escribe el 3.1).
| C (azul): en la línea $2B, VSTART = 5, VSTOP = $40 ($140), el puntero, sin planos; en la $2C, un plano; en la $F4,
|   sin planos. Como la lista del Kickstart 1.3.
| D (amarillo): como C, pero VSTART = $30 (fuera del borrado) y VSTOP = $40 ($140, después del final del cuadro).
| E (cian), F (magenta), G (blanco): como C, con VSTART = 2, 3 y 4.
| H (naranja): como A, pero con VSTART = 5 al empezar el cuadro.
| I (blanco, en alta): la forma de la lista del Kickstart 3.1. Al empezar el cuadro, DDFSTRT = $18 y DDFSTOP = $20,
|   la ventana de la línea 1 a la $102 y salta a COP2LC en la línea $0C; allí, en la $61, un plano en alta, DDFSTRT =
|   $40 y DDFSTOP = $D0 (cuando la lectura de esa línea ya paró en $20), desplazamiento 4 y el puntero. En OCS la
|   línea $61 no vuelve a leer: la imagen sale corrida una línea (la $62), no dos.
|
| El plano (40 bytes por fila, 256 filas, en $10000): la fila r lleva r en su primera palabra, una regla en el último
| byte de cada 8 filas y un rectángulo en las filas 16 a 79 (bytes 10 a 29). Así se ve si la imagen sale corrida.
| ventana.bin va en git. maquina.sh la rellena hasta 256 KB con ceros; maquina_oraculo.sh, con la suma de
| comprobación de una ROM del Amiga, para FS-UAE.

	.text
	.globl	_start
_start:
	.long	0x00080000		| SSP
	.long	inicio			| PC

	.equ	MAPA, 0x10000
	.equ	LISTAS, 0x1000

inicio:
	lea	0xdff000,a5
	move.w	#0x7fff,0x9a(a5)	| INTENA: todo tapado
	move.w	#0x7fff,0x96(a5)	| DMACON: todo apagado
	move.b	#0x03,0xbfe201		| OVL a 0: la chip RAM en 0
	move.b	#0x02,0xbfe001

	| El plano.
	lea	MAPA,a0
	moveq	#0,d0			| fila
1:	move.w	d0,(a0)
	moveq	#0,d1
	cmp.w	#16,d0
	blt.s	2f
	cmp.w	#80,d0
	bge.s	2f
	moveq	#-1,d1
2:	moveq	#2,d2			| bytes 2 a 9: 0
3:	clr.b	(a0,d2.w)
	addq.w	#1,d2
	cmp.w	#10,d2
	blt.s	3b
4:	move.b	d1,(a0,d2.w)		| bytes 10 a 29: el rectángulo
	addq.w	#1,d2
	cmp.w	#30,d2
	blt.s	4b
5:	clr.b	(a0,d2.w)		| bytes 30 a 38: 0
	addq.w	#1,d2
	cmp.w	#39,d2
	blt.s	5b
	moveq	#0,d1
	move.w	d0,d3
	and.w	#7,d3
	bne.s	6f
	moveq	#-1,d1
6:	move.b	d1,39(a0)		| la regla
	lea	40(a0),a0
	addq.w	#1,d0
	cmp.w	#256,d0
	blt.s	1b

	| Las cuatro listas, de ROM a chip RAM.
	lea	listas(pc),a0
	lea	LISTAS,a1
	move.w	#(fin_listas-listas)/2-1,d0
7:	move.w	(a0)+,(a1)+
	dbf	d0,7b

	move.w	#0x8380,0x96(a5)	| DMAEN, BPLEN, COPEN

escenas:
	lea	LISTAS+(lista_a-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_b-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_c-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_d-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_e-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_f-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_g-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista_h-listas),a0
	bsr.s	escena
	lea	LISTAS+(lista2_i-listas),a0
	move.l	a0,0x84(a5)		| COP2LC
	lea	LISTAS+(lista_i-listas),a0
	bsr.s	escena
	bra.s	escenas

| Pone la lista de a0 en COP1LC (el Copper la toma en el cuadro siguiente) y espera 150 cuadros.
escena:
	move.l	a0,0x80(a5)
	move.w	#149,d7
1:	move.w	#0x0020,0x9c(a5)	| INTREQ: VERTB a 0
2:	btst	#5,0x1f(a5)		| INTREQR: VERTB
	beq.s	2b
	dbf	d7,1b
	rts

	.equ	DIWSTRT, 0x08e
	.equ	DIWSTOP, 0x090
	.equ	DDFSTRT, 0x092
	.equ	DDFSTOP, 0x094
	.equ	BPL1PTH, 0x0e0
	.equ	BPL1PTL, 0x0e2
	.equ	BPLCON0, 0x100
	.equ	BPLCON1, 0x102
	.equ	BPL1MOD, 0x108
	.equ	COLOR00, 0x180
	.equ	COLOR01, 0x182
	.equ	DIWHIGH, 0x1e4

	.macro	MOV reg, valor
	.word	\reg, \valor
	.endm
	.macro	WAIT v
	.word	(((\v)&0xff)<<8)+1, 0xfffe
	.endm
	.macro	FIN
	.word	0xffff, 0xfffe
	.endm

	.balign	4
listas:
lista_a:
	MOV	DIWSTRT, 0x0181
	MOV	DIWSTOP, 0x0281
	MOV	BPLCON0, 0x0200
	MOV	BPLCON1, 0
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	WAIT	0x61
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xf00
	MOV	DIWSTRT, 0x6381
	MOV	DIWSTOP, 0xf4c1
	MOV	BPLCON0, 0x1200
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	FIN
lista_b:
	MOV	DIWSTRT, 0x0181
	MOV	DIWSTOP, 0x0281
	MOV	DIWHIGH, 0x0000
	MOV	BPLCON0, 0x0200
	MOV	BPLCON1, 0
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	WAIT	0x61
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0x0f0
	MOV	DIWSTRT, 0x6381
	MOV	DIWSTOP, 0xf4c1
	MOV	DIWHIGH, 0x2000
	MOV	BPLCON0, 0x1200
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	FIN
lista_c:
	MOV	BPLCON1, 0
	WAIT	0x2b
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0x00f
	MOV	DIWSTRT, 0x0581
	MOV	BPLCON0, 0x0200
	MOV	DIWSTOP, 0x40c1
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	WAIT	0x2c
	MOV	BPLCON0, 0x1200
	WAIT	0xf4
	MOV	BPLCON0, 0x0200
	FIN
lista_d:
	MOV	BPLCON1, 0
	WAIT	0x2b
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xff0
	MOV	DIWSTRT, 0x3081
	MOV	BPLCON0, 0x0200
	MOV	DIWSTOP, 0x40c1
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	WAIT	0x2c
	MOV	BPLCON0, 0x1200
	WAIT	0xf4
	MOV	BPLCON0, 0x0200
	FIN
lista_e:
	MOV	BPLCON1, 0
	WAIT	0x2b
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0x0ff
	MOV	DIWSTRT, 0x0281
	MOV	BPLCON0, 0x0200
	MOV	DIWSTOP, 0x40c1
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	WAIT	0x2c
	MOV	BPLCON0, 0x1200
	WAIT	0xf4
	MOV	BPLCON0, 0x0200
	FIN
lista_f:
	MOV	BPLCON1, 0
	WAIT	0x2b
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xf0f
	MOV	DIWSTRT, 0x0381
	MOV	BPLCON0, 0x0200
	MOV	DIWSTOP, 0x40c1
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	WAIT	0x2c
	MOV	BPLCON0, 0x1200
	WAIT	0xf4
	MOV	BPLCON0, 0x0200
	FIN
lista_g:
	MOV	BPLCON1, 0
	WAIT	0x2b
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xfff
	MOV	DIWSTRT, 0x0481
	MOV	BPLCON0, 0x0200
	MOV	DIWSTOP, 0x40c1
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	WAIT	0x2c
	MOV	BPLCON0, 0x1200
	WAIT	0xf4
	MOV	BPLCON0, 0x0200
	FIN
lista_h:
	MOV	DIWSTRT, 0x0581
	MOV	DIWSTOP, 0x0281
	MOV	BPLCON0, 0x0200
	MOV	BPLCON1, 0
	MOV	DDFSTRT, 0x38
	MOV	DDFSTOP, 0xd0
	WAIT	0x61
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xf80
	MOV	DIWSTRT, 0x6381
	MOV	DIWSTOP, 0xf4c1
	MOV	BPLCON0, 0x1200
	MOV	BPL1MOD, 0
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	FIN
lista_i:
	MOV	BPL1PTH, 0x0000
	MOV	BPLCON0, 0x8303
	MOV	0x106, 0x0c00
	MOV	COLOR00, 0x0000
	MOV	0x1fe, 0x0e00
	MOV	0x1fe, 0x0414
	MOV	0x1fe, 0x0c00
	MOV	0x1fc, 0x0000
	MOV	DIWSTRT, 0x0181
	MOV	DIWSTOP, 0x0281
	MOV	DIWHIGH, 0x0000
	MOV	DDFSTRT, 0x0018
	MOV	DDFSTOP, 0x0020
	MOV	0x104, 0x0024
	WAIT	0x0c
	WAIT	0x0c
	MOV	0x08a, 0x0000		| COPJMP2
	MOV	0x106, 0x0c00
	FIN
lista2_i:
	WAIT	0x61
	MOV	COLOR00, 0x000
	MOV	COLOR01, 0xfff
	MOV	DIWSTRT, 0x6395
	MOV	BPLCON0, 0x9302
	MOV	0x104, 0x0024
	MOV	0x106, 0x0c00
	MOV	DIWSTOP, 0xf4ad
	MOV	DDFSTRT, 0x0040
	MOV	DDFSTOP, 0x00d0
	MOV	BPLCON1, 0x0044
	MOV	BPL1MOD, 0xffdc
	MOV	0x10a, 0xffdc
	MOV	BPL1PTH, 0x0001
	MOV	BPL1PTL, 0x0000
	MOV	DIWHIGH, 0x2000
	FIN
fin_listas:
