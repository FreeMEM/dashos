| M1 (docs/CHIPS_LOOP.md): una ROM de prueba para la máquina entera (caja-amiga --maquina), propia, sin nada del
| Kickstart. maquina.sh la rellena hasta 256 KB y la arranca con CAJA_AMIGA_TRAZA=maquina. Dice cómo va con COLOR00,
| que sale en la traza: $001 al empezar, $002-$006 tras cada paso, $0F0 si todo fue bien y $F0n si falló el paso n.
| Después se queda en STOP con todas las interrupciones tapadas (la hora sigue saltando de cuadro en cuadro).
|
| 1. La ROM de 256 KB se ve en $F80000, en $FC0000 y en $E00000, y con OVL también en 0.
| 2. Sin OVL (CIA-A: DDRA $03, PRA $00), en 0 está la chip RAM, repetida en $080000 (512 KB).
| 3. VERTB (nivel 3, autovector 27, en $6C): 50 interrupciones esperando con STOP. maquina.sh mide la hora entre
|    COLOR00 $003 y $004: un segundo (50 cuadros de 20 ms).
| 4. El temporizador A del CIA-A (PORTS, nivel 2, autovector 26, en $68), una vez, con 709 pulsos.
| 5. Lo que no hay: $200000 lee 0, el reloj ($DC0001) $40, la autoconfiguración ($E80000) $FF.
| 6. RESET: OVL vuelve a 1 (la ROM en 0) e INTENA a 0.

	.text
	.globl	_start
_start:
	.long	0x00080000		| SSP
	.long	inicio			| PC

inicio:
	lea	0xdff000,a5
	move.w	#0x001,0x180(a5)

	| 1. La ROM y sus espejos.
	moveq	#1,d0
	move.l	0xf80000,d1
	cmp.l	0xfc0000,d1
	bne	mal
	cmp.l	0xe00000,d1
	bne	mal
	cmp.l	0x000000,d1
	bne	mal
	move.w	#0x002,0x180(a5)

	| 2. OVL a 0: la chip RAM.
	moveq	#2,d0
	move.b	#0x03,0xbfe201		| DDRA: OVL y LED, salidas
	move.b	#0x00,0xbfe001		| PRA
	tst.l	0x000000
	bne	mal
	move.l	#0x12345678,0x100
	cmp.l	#0x12345678,0x80100
	bne	mal
	move.w	#0x003,0x180(a5)

	| 3. VERTB, 50 veces, esperando en STOP.
	moveq	#3,d0
	move.l	#vertb,0x6c
	move.w	#0x7fff,0x9a(a5)
	move.w	#0x7fff,0x9c(a5)
	moveq	#0,d7
	move.w	#0xc020,0x9a(a5)	| INTEN y VERTB
1:	stop	#0x2000
	cmp.w	#50,d7
	blo.s	1b
	move.w	#0x2700,sr
	move.w	#0x0020,0x9a(a5)
	move.w	#0x004,0x180(a5)

	| 4. El temporizador A del CIA-A, una vez: PORTS, nivel 2.
	moveq	#4,d0
	move.l	#ports,0x68
	moveq	#0,d6
	move.b	#0x7f,0xbfed01		| ICR: todas las máscaras a 0
	tst.b	0xbfed01
	move.b	#0xc5,0xbfe401		| TALO: 709 = $2C5
	move.b	#0x02,0xbfe501		| TAHI
	move.b	#0x81,0xbfed01		| ICR: la máscara de TA
	move.w	#0x7fff,0x9c(a5)
	move.w	#0xc008,0x9a(a5)	| INTEN y PORTS
	move.b	#0x19,0xbfee01		| CRA: START, una vez, carga forzada
2:	stop	#0x2000
	tst.w	d6
	beq.s	2b
	move.w	#0x2700,sr
	move.w	#0x005,0x180(a5)

	| 5. Lo que no hay.
	moveq	#5,d0
	tst.l	0x200000
	bne	mal
	cmp.b	#0x40,0xdc0001
	bne	mal
	cmp.b	#0xff,0xe80000
	bne	mal
	move.w	#0x006,0x180(a5)

	| 6. RESET.
	moveq	#6,d0
	reset
	move.l	0xf80000,d1
	cmp.l	0x000000,d1
	bne	mal
	tst.w	0x1c(a5)		| INTENAR
	bne	mal

	move.w	#0x0f0,0x180(a5)
3:	stop	#0x2700
	bra.s	3b

mal:	or.w	#0xf00,d0
	move.w	d0,0x180(a5)
4:	stop	#0x2700
	bra.s	4b

vertb:	addq.w	#1,d7
	move.w	#0x0020,0xdff09c
	move.w	#0x0020,0xdff09c
	rte

ports:	tst.b	0xbfed01		| leer el ICR lo borra
	addq.w	#1,d6
	move.w	#0x0008,0xdff09c
	rte
