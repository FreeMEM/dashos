/* SPDX-License-Identifier: MPL-2.0 */
/* DashOS, gráficas nativas: lo que el programa de prueba en Linux pone del aparato de mentira (plataforma_linux.c). */
#ifndef DASHOS_DRM_PLATAFORMA_LINUX_H
#define DASHOS_DRM_PLATAFORMA_LINUX_H
#include <stdint.h>
#include "plataforma.h"
/* El aparato: su "compatible" y sus recursos; `memoria[i]` son los valores de partida de los registros del recurso i. */
void plat_linux_aparato(const char *compatible, const struct plat_recurso *r, int n, uint8_t **memoria);
/* Dónde quedaron los registros del recurso r tras plat_registros (el aparato de prueba los mira y cambia ahí). */
uint8_t *plat_linux_registros_va(int r);
/* Lanza la interrupción del recurso r. */
void plat_linux_irq(int r);
#endif
