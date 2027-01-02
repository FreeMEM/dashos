# Zona GPL de DashOS

Lo que hay aquí es **GPL-2.0** (o GPL-2.0+ donde lo diga cada fichero), no MPL como el resto de DashOS (AGENTS.md,
regla 7). Decisión del usuario del 2026-12-12: va en este repositorio, en su propio directorio.

- `linux/`: ficheros de Linux tal cual, con su cabecera de licencia. Los copia `tools/drm_fuentes.py`; su lista y su
  versión están en `linux/ORIGEN`. Las licencias de Linux, en `linux/COPYING` y `linux/LICENSES/`.
- `parches/linux/`: los cambios de DashOS a esos ficheros. Son GPL, como lo que cambian.

Hoy: el controlador **v3d** (la GPU de la Raspberry Pi 4 y 5) y `drm_gem_shmem_helper.c`, que pide v3d. Se compilan
solo en el proceso `drm-v3d` (`drm/`, `docs/GPU_NATIVA_LOOP.md`), que habla con DashOS por canales. Ese proceso junta
v3d con código MPL (`drm/`) y BSD/MIT (`third_party/freebsd`, `third_party/drm-kmod`): el programa entero se reparte
como GPL-2.0, lo que MPL-2.0 permite. Los ficheros MPL siguen siendo MPL.

Nada de aquí entra en el kernel ni en ficheros MPL, ni copiado ni traducido. Quien reparta DashOS con este proceso
ofrece su código fuente: este directorio y lo que enlaza.
