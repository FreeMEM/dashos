# Seleccionar, copiar y pegar en los campos de texto del kit

2026-12-26, rama `campo-seleccion` (lo pidió el usuario: en la barra de direcciones de Tachyon no se podía).

- `Campo`: un clic pone el cursor donde se pulsa; arrastrar, Mayúsculas con las flechas, Inicio y Fin, el doble clic
  (una palabra), el triple y Ctrl+A (todo) seleccionan. Escribir, borrar o pegar cambia lo seleccionado. Ctrl con las
  flechas va por palabras. Ctrl+C y Ctrl+X, sin nada seleccionado, siguen llevándose todo.
- Un texto más largo que el campo se desplaza para que se vea el cursor (`DESPLAZADO_X`); sin el foco se ve desde el
  principio. Lo seleccionado va de `ANCLA` (atributo nuevo) a `CURSOR`.
- Ctrl con A, C, X o V en un campo es suyo, aunque un menú tenga ese atajo.
- kit-c atiende ya lo que copian y pegan los campos: `dash_ui_portapapeles(leer, poner)` le da el portapapeles del
  sistema. Sin llamarla (hoy, en DashOS), lo copiado se pega solo dentro del programa.

Pruebas: las de `kit/` (dos nuevas) y Tachyon en Linux con teclado y ratón de verdad en un Xvfb, copiando a un programa
GTK y pegando de él.

Queda: en DashOS, unir kit-c con el portapapeles del compositor (`usuario/src/portapapeles_cliente.rs`). Sin probar en
DashOS ni en Windows.
