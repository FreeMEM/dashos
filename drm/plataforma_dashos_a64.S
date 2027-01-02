/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, gráficas nativas (plataforma_dashos.c): el _start del controlador, las llamadas al kernel y la entrada de
   los hilos. El kernel guarda x18 en cada cambio de hilo (vectores.s): ahí va el pcpu del FreeBSD mínimo. */
	.text
	.global _start
_start:
	mov	x29, #0
	mov	x30, #0
	bl	drm_principal_dashos
	mov	x8, #44		/* proceso_salir */
	svc	#0
	b	.

/* long dashos_sc(long n, long a, long b, long c, long d, long e, long *x1): x8 el número, x0 a x4 los argumentos;
   devuelve x0, y x1 en *x1 si no es nulo. */
	.global dashos_sc
dashos_sc:
	mov	x8, x0
	mov	x0, x1
	mov	x1, x2
	mov	x2, x3
	mov	x3, x4
	mov	x4, x5
	svc	#0
	cbz	x6, 1f
	str	x1, [x6]
1:	ret

/* La entrada de un hilo (plat_hilo_crear): x0 apunta a f, arg y x18, en el tope de su pila. */
	.global plat_dashos_hilo
plat_dashos_hilo:
	ldr	x9, [x0]
	ldr	x18, [x0, #16]
	ldr	x0, [x0, #8]
	mov	x29, #0
	mov	x30, #0
	blr	x9
	bl	plat_hilo_salir
	b	.
