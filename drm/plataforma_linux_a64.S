/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, gráficas nativas (plataforma_linux.c): el _start del programa de prueba y el clone de los hilos en Linux. */
	.text
	.global _start
_start:
	mov	x29, #0
	mov	x30, #0
	bl	drm_principal_linux
	mov	x8, #94		/* exit_group */
	svc	#0

/* long plat_linux_clonar(long marcas, void *pila): en la pila del hilo nuevo, f, arg y x18. */
	.global plat_linux_clonar
plat_linux_clonar:
	mov	x2, #0
	mov	x3, #0
	mov	x4, #0
	mov	x8, #220	/* clone */
	svc	#0
	cbnz	x0, 1f
	/* El hilo nuevo. */
	ldp	x9, x0, [sp]
	ldr	x18, [sp, #16]
	mov	x29, #0
	mov	x30, #0
	blr	x9
	bl	plat_hilo_salir
1:	ret
