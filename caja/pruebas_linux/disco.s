| N1 (docs/CHIPS_LOOP.md, fase 3): el bloque de arranque del ADF propio de arranque (tools/adf_propio.py lo mete en los
| bloques 0 y 1 con su suma). Nada del Kickstart: solo lo que cuenta el manual de las ROM Kernel de un bloque de arranque
| (lo llama strap con A1 = la IOStdReq de trackdisk.device de DF0 y A6 = SysBase) y los registros de los chips.
|
| Escribe por el puerto serie (SERDAT a mano, 9600 baudios), y con trackdisk.device:
| - TD_CHANGESTATE (0: hay disco) y TD_PROTSTATUS (no 0: protegido);
| - el bloque 2, con la marca "N1CO" y los 16 colores de las barras;
| - bloques sueltos por todo el disco (las dos caras, los cilindros 0, 1, 40 y 79), con su número en la primera palabra
|   larga y un patrón en el resto (el de adf_propio.py: el byte i es (31 * bloque + 7 * i) & $FF): de cada uno dice si
|   está bien y la suma de sus palabras largas;
| - TD_MOTOR a 0 (apaga el motor).
| Después pinta la pantalla: Disable(), todo el DMA apagado menos el del Copper, los sprites quietos, y una lista del
| Copper propia con 16 barras de 14 líneas de COLOR00 (de la línea $2C a la $FE) con los colores del bloque 2. Y se queda
| ahí. Si algo falla, las barras salen rojas y la línea de la serie dice "MAL".
|
| disco.bin (en git; con el ensamblador del Amiga de /opt/amiga, ver el Makefile) es el código desde el byte 12 del
| bloque de arranque: adf_propio.py le pone delante "DOS", 0, la suma y el bloque raíz (880).

	.text
	.globl	_start
_start:
	movem.l	d2-d7/a2-a6,-(sp)
	move.l	a1,a5			| la IOStdReq de DF0
	lea	0xdff000,a4
	move.w	#368,0x32(a4)		| SERPER: 3546895 / 9600 - 1
	lea	m_hola(pc),a0
	bsr	texto

	| 1 KB de chip RAM: 512 bytes para leer y 512 para la lista del Copper.
	move.l	#1024,d0
	move.l	#0x10002,d1		| MEMF_CHIP | MEMF_CLEAR
	jsr	-198(a6)		| AllocMem
	move.l	d0,a3
	tst.l	d0
	beq	quieto
	moveq	#0,d6			| fallos

	moveq	#14,d0			| TD_CHANGESTATE
	lea	m_cambio(pc),a0
	bsr	orden
	moveq	#15,d0			| TD_PROTSTATUS
	lea	m_prot(pc),a0
	bsr	orden

	| El bloque 2: los colores, a la lista del Copper.
	moveq	#2,d7
	bsr	leer
	bne.s	1f
	cmp.l	#0x4e31434f,(a3)	| "N1CO"
	beq.s	2f
1:	addq.l	#1,d6
	lea	m_colores_mal(pc),a0
	bsr	texto
	bra.s	3f
2:	lea	m_colores(pc),a0
	bsr	texto
3:	bsr	lista

	| Los bloques sueltos.
	lea	bloques(pc),a2
4:	move.w	(a2)+,d7
	bmi.s	9f
	ext.l	d7
	bsr	leer
	bne.s	6f
	| La primera palabra larga es el número; el byte i, (31 * bloque + 7 * i) & $FF.
	cmp.l	(a3),d7
	bne.s	6f
	move.l	d7,d1
	mulu.w	#31,d1
	add.l	#28,d1			| i = 4
	lea	4(a3),a0
	move.w	#507,d2
5:	cmp.b	(a0)+,d1
	bne.s	6f
	addq.l	#7,d1
	dbra	d2,5b
	lea	m_bien(pc),a0
	bra.s	7f
6:	addq.l	#1,d6
	lea	m_mal(pc),a0
7:	move.l	a0,-(sp)
	lea	m_bloque(pc),a0
	bsr	texto
	move.l	d7,d0
	moveq	#4,d1
	bsr	hex
	move.l	(sp)+,a0
	bsr	texto
	| La suma de sus 128 palabras largas.
	move.l	a3,a0
	moveq	#0,d0
	moveq	#127,d2
8:	add.l	(a0)+,d0
	dbra	d2,8b
	moveq	#8,d1
	bsr	hex
	lea	m_fin(pc),a0
	bsr	texto
	bra.s	4b

9:	moveq	#9,d0			| TD_MOTOR, a 0
	lea	m_motor(pc),a0
	bsr	orden

	| El resumen.
	lea	m_todo(pc),a0
	bsr	texto
	lea	m_bien(pc),a0
	tst.l	d6
	beq.s	1f
	lea	m_mal(pc),a0
1:	bsr	texto
	lea	m_fin(pc),a0
	bsr	texto

	| La pantalla: con fallos, todas las barras rojas.
	tst.l	d6
	beq.s	2f
	lea	512+14(a3),a0		| el color de la primera barra
	moveq	#15,d2
1:	move.w	#0x0f00,(a0)
	addq.l	#8,a0
	dbra	d2,1b
2:	jsr	-120(a6)		| Disable
	move.w	#0x7fff,0x96(a4)	| DMACON: todo apagado
	lea	512(a3),a0
	move.l	a0,0x80(a4)		| COP1LC
	move.w	d0,0x88(a4)		| COPJMP1
	move.w	#0x8280,0x96(a4)	| DMAEN | COPEN
	lea	0x140(a4),a0		| SPR0POS: los ocho sprites, quietos
	moveq	#7,d2
3:	clr.l	(a0)+
	clr.l	(a0)+
	dbra	d2,3b
	lea	m_pantalla(pc),a0
	bsr	texto
quieto:	bra.s	quieto

| leer: el bloque D7 a A3 (512 bytes) con CMD_READ. Z a 1 si fue bien (io_Error a 0).
leer:
	move.l	a5,a1
	move.w	#2,28(a1)		| io_Command: CMD_READ
	move.l	#512,36(a1)		| io_Length
	move.l	a3,40(a1)		| io_Data
	move.l	d7,d0
	moveq	#9,d1
	lsl.l	d1,d0
	move.l	d0,44(a1)		| io_Offset
	jsr	-456(a6)		| DoIO
	move.l	a5,a1
	tst.b	31(a1)			| io_Error
	rts

| orden: la orden D0 de trackdisk (sin datos); escribe el texto A0, io_Actual e io_Error.
orden:
	move.l	a0,-(sp)
	move.l	a5,a1
	move.w	d0,28(a1)
	clr.l	36(a1)			| io_Length (TD_MOTOR: 0, apagar)
	jsr	-456(a6)		| DoIO
	move.l	(sp)+,a0
	bsr	texto
	move.l	32(a5),d0		| io_Actual
	moveq	#8,d1
	bsr	hex
	lea	m_error(pc),a0
	bsr	texto
	moveq	#0,d0
	move.b	31(a5),d0		| io_Error
	moveq	#2,d1
	bsr	hex
	lea	m_fin(pc),a0
	bra	texto

| lista: la lista del Copper en A3 + 512 con los 16 colores de A3 + 4. Sin planos; COLOR00 negro hasta la línea $2C.
lista:
	lea	512(a3),a0
	lea	4(a3),a1
	move.l	#0x01000200,(a0)+	| BPLCON0 = $0200
	move.l	#0x01800000,(a0)+	| COLOR00 = 0
	move.l	#0x2c07fffe,d0		| WAIT en la línea $2C
	moveq	#15,d2
1:	move.l	d0,(a0)+
	move.w	#0x0180,(a0)+
	move.w	(a1)+,(a0)+
	add.l	#0x0e000000,d0		| 14 líneas más
	dbra	d2,1b
	move.l	#0xfffffffe,(a0)
	rts

| texto: la cadena de A0 (acaba en 0) por el puerto serie.
texto:
	move.b	(a0)+,d0
	beq.s	2f
	bsr.s	byte
	bra.s	texto
2:	rts

| byte: D0.b por el puerto serie, cuando SERDATR dice que el búfer está vacío (TBE, bit 13).
byte:
1:	btst	#5,0x18(a4)
	beq.s	1b
	and.w	#0xff,d0
	or.w	#0x100,d0		| el bit de parada
	move.w	d0,0x30(a4)		| SERDAT
	rts

| hex: los D1 dígitos de abajo de D0, en hexadecimal.
hex:
	move.l	d3,-(sp)
	move.l	d0,d3
	moveq	#8,d0
	sub.l	d1,d0
	lsl.l	#2,d0
	rol.l	d0,d3			| el primer dígito, arriba
	subq.l	#1,d1
1:	rol.l	#4,d3
	move.l	d3,d0
	and.w	#15,d0
	add.b	#48,d0
	cmp.b	#58,d0
	blt.s	2f
	addq.b	#7,d0
2:	bsr.s	byte
	dbra	d1,1b
	move.l	(sp)+,d3
	rts

| Los bloques sueltos: cilindro 0 (cara de abajo y de arriba), 1, 40 (los dos del bloque raíz) y 79 (el último).
bloques:
	.word	3, 10, 11, 21, 27, 879, 881, 1749, 1759, -1

m_hola:	.asciz	"\nN1: arranca el bloque de arranque del ADF propio\n"
m_cambio:	.asciz	"N1: TD_CHANGESTATE "
m_prot:	.asciz	"N1: TD_PROTSTATUS "
m_motor:	.asciz	"N1: TD_MOTOR "
m_error:	.asciz	" error "
m_colores:	.asciz	"N1: bloque 0002 bien, los colores\n"
m_colores_mal:	.asciz	"N1: bloque 0002 MAL, sin los colores\n"
m_bloque:	.asciz	"N1: bloque "
m_bien:	.asciz	" bien "
m_mal:	.asciz	" MAL "
m_todo:	.asciz	"N1: todo"
m_pantalla:	.asciz	"N1: la pantalla, pintada\n"
m_fin:	.asciz	"\n"
	.even
