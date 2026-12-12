/* SPDX-License-Identifier: MPL-2.0 */
/*
    DashOS, gráficas nativas (docs/GPU_NATIVA_LOOP.md): el arranque del proceso del controlador. Pone en marcha el
    FreeBSD mínimo, corre los SYSINIT (los module_init de la LinuxKPI, del núcleo de DRM y de dma-buf) y sondea los
    aparatos. Quien llama (la plataforma) ya hizo plat_iniciar.
*/
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include "fbsd/fbsd.h"

int dashos_aparatos_sondear(void);

SET_DECLARE(sysinit_set, struct sysinit);

/* Los SYSINIT por subsistema y orden, como mi_startup (los iguales, en el orden en que están). */
void fbsd_sysinit(void)
{
	struct sysinit **p, **lista;
	int n = 0;
	SET_FOREACH(p, sysinit_set)
		n++;
	lista = fbsd_normal(sizeof(*lista) * (n ? n : 1), 16);
	n = 0;
	SET_FOREACH(p, sysinit_set)
		lista[n++] = *p;
	for (int i = 1; i < n; i++) {
		struct sysinit *s = lista[i];
		int j = i;
		while (j > 0 && (lista[j - 1]->subsystem > s->subsystem ||
		    (lista[j - 1]->subsystem == s->subsystem && lista[j - 1]->order > s->order))) {
			lista[j] = lista[j - 1];
			j--;
		}
		lista[j] = s;
	}
	for (int i = 0; i < n; i++)
		lista[i]->func(lista[i]->udata);
	fbsd_normal_soltar(lista);
}

/* Todo en marcha: cuántos aparatos quedaron sondeados. */
int drm_arrancar(void)
{
	fbsd_hilos_iniciar();
	fbsd_tiempo_iniciar();
	fbsd_tareas_iniciar();
	fbsd_sysinit();
	int n = dashos_aparatos_sondear();
	printf("drm: %d aparato(s) en marcha\n", n);
	return n;
}
