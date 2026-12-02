# S42. Perfiles del kernel en vez de varios kernels

Idea del usuario del 2026-12-02 (como los kernels de CachyOS, pero sin compilar varios): un solo kernel de DashOS y
configuraciones hechas que se eligen y se retocan en Ajustes. Estado: aprobada como idea, sin diseñar del todo.

## Los perfiles

| Perfil | Para qué | Lo que cambia |
|---|---|---|
| Escritorio (de serie) | Uso diario | Turnos cortos para lo que tiene ventana delante; el sonido y la entrada con plazo |
| Baja latencia | Música, juegos, la caja Amiga | Turnos más cortos, el reloj más fino, núcleos apartados para el sonido o la caja |
| Ahorro | Portátiles, la Pi con batería | Menos despertares (sin tic cuando no hay nada), núcleos dormidos, frecuencias bajas |
| Rendimiento | Compilar, servidores | Turnos largos, todos los núcleos, sin ahorro |

## Lo que mueve cada perfil

- El planificador: lo que dura un turno, las prioridades y en qué núcleos va cada cosa (lo que en CachyOS cambian BORE
  o EEVDF). Hoy fijo en `base/planificador.rs`: pasa a leerse de una tabla que se puede cambiar en marcha.
- El reloj del sistema (cada cuánto despierta) y el modo sin tic.
- PCID en x86 (hoy una opción al compilar, `pcid`) y las mitigaciones de seguridad: lo que se pueda decidir al
  arrancar.
- La memoria: zram, los topes de cada grupo, el aviso de memoria baja.
- La energía: la frecuencia de los núcleos y cuáles duermen.

## Cómo se elige

- En Ajustes, una categoría "Sistema" con el perfil y, debajo, cada valor que se puede retocar (con la lista de
  ajustes del kit). Y la orden `Ajuste perfil <nombre>` en la consola.
- El perfil va en un fichero de texto (`ENVARC:Sistema/perfil`); el kernel lo recibe por una llamada con permiso
  (solo `sesiones` o `centro` la tienen) y aplica lo que se puede en marcha; lo de arranque, al siguiente.
- Muchas políticas no están en el kernel sino en servicios (el sonido, la red, el compositor): su parte del perfil
  se la reparte `sesiones`.

## Lo que solo se puede al compilar

Las instrucciones de las CPU nuevas (x86-64-v3 y v4, AVX-512; en ARM, SVE): se compilan varias versiones de las
funciones que más trabajan (copiar memoria, comprimir, componer la pantalla) y el kernel elige la buena al arrancar
según la CPU. Sigue siendo un solo kernel.
